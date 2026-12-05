use crossbeam_channel::{bounded, Receiver};
use eframe::egui;
use portable_pty::{
    native_pty_system, Child, CommandBuilder, MasterPty, PtySize,
};
use std::io::{Read, Write};
use std::path::Path;
use vt100::{MouseProtocolEncoding, MouseProtocolMode, Parser};

pub struct Session {
    parser: Parser,
    writer: Box<dyn Write + Send>,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    rx: Receiver<Vec<u8>>,
    size: (u16, u16),
    last_bell: usize,
    pub max_scrollback: usize,
    pub bell: bool,
    pub exit: Option<i32>,
    pub title: String,
    default_title: String,
    pub sel_start: Option<(u16, u16)>,
    pub sel_end: Option<(u16, u16)>,
    selecting: bool,
}

impl Session {
    pub fn spawn(
        shell: &str,
        rows: u16,
        cols: u16,
        scrollback: usize,
        ctx: egui::Context,
    ) -> Result<Self, String> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: rows.max(1),
                cols: cols.max(1),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|error| format!("cannot open a pty: {error}"))?;

        let mut cmd = CommandBuilder::new(shell);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "TerminalF");
        cmd.env("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"));
        if let Some(home) = dirs::home_dir() {
            cmd.cwd(home.as_os_str().to_os_string());
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|error| format!("cannot start {shell}: {error}"))?;
        drop(pair.slave);

        let mut master = pair.master;
        let mut reader = master
            .try_clone_reader()
            .map_err(|error| format!("cannot read from the pty: {error}"))?;
        let writer = master
            .take_writer()
            .map_err(|error| format!("cannot write to the pty: {error}"))?;

        let (tx, rx) = bounded::<Vec<u8>>(256);
        let wake = ctx.clone();
        std::thread::Builder::new()
            .name("terminal-f-reader".to_owned())
            .spawn(move || {
                let mut buffer = [0u8; 16 * 1024];
                loop {
                    match reader.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(read) => {
                            if tx.send(buffer[..read].to_vec()).is_err() {
                                break;
                            }
                            wake.request_repaint();
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
            })
            .map_err(|error| format!("cannot start the pty reader: {error}"))?;

        let default_title = Path::new(shell)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(shell)
            .to_owned();

        Ok(Self {
            parser: Parser::new(rows.max(1), cols.max(1), scrollback),
            writer,
            master,
            child,
            rx,
            size: (rows.max(1), cols.max(1)),
            last_bell: 0,
            max_scrollback: 0,
            bell: false,
            exit: None,
            title: default_title.clone(),
            default_title,
            sel_start: None,
            sel_end: None,
            selecting: false,
        })
    }

    pub fn poll(&mut self) {
        while let Ok(chunk) = self.rx.try_recv() {
            self.parser.process(&chunk);
        }

        if self.exit.is_none() {
            if let Ok(Some(status)) = self.child.try_wait() {
                self.exit = Some(status.exit_code() as i32);
            }
        }

        let old_offset = self.parser.screen().scrollback();
        self.parser.set_scrollback(usize::MAX);
        self.max_scrollback = self.parser.screen().scrollback();
        self.parser.set_scrollback(old_offset);

        let screen = self.parser.screen();
        let bell = screen.audible_bell_count() + screen.visual_bell_count();
        if bell < self.last_bell {
            self.last_bell = bell;
        } else if bell > self.last_bell {
            self.last_bell = bell;
            self.bell = true;
        }

        let title = screen.title();
        if !title.is_empty() && title != self.title {
            self.title = title.to_owned();
        } else if self.title.is_empty() {
            self.title = self.default_title.clone();
        }
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) {
        let _ = self.writer.write_all(bytes);
        let _ = self.writer.flush();
    }

    pub fn resize(&mut self, rows: u16, cols: u16, pixel_width: u16, pixel_height: u16) {
        let rows = rows.max(1);
        let cols = cols.max(1);
        if self.size == (rows, cols) {
            return;
        }
        self.size = (rows, cols);
        self.parser.set_size(rows, cols);
        let _ = self.master.resize(PtySize {
            rows,
            cols,
            pixel_width,
            pixel_height,
        });
        self.clear_selection();
    }

    pub fn screen(&self) -> &vt100::Screen {
        self.parser.screen()
    }

    pub fn scrollback(&self) -> usize {
        self.parser.screen().scrollback()
    }

    pub fn max_scrollback(&mut self) -> usize {
        let old = self.parser.screen().scrollback();
        self.parser.set_scrollback(usize::MAX);
        let max = self.parser.screen().scrollback();
        self.parser.set_scrollback(old);
        max
    }

    pub fn scroll_by(&mut self, lines: i32) {
        let old = self.parser.screen().scrollback() as i32;
        let max = self.max_scrollback() as i32;
        let next = (old + lines).clamp(0, max) as usize;
        self.parser.set_scrollback(next);
    }

    pub fn scroll_to_bottom(&mut self) {
        self.parser.set_scrollback(0);
    }

    pub fn clear_bell(&mut self) {
        self.bell = false;
    }

    pub fn exit_code(&self) -> Option<i32> {
        self.exit
    }

    pub fn mouse_mode(&self) -> MouseProtocolMode {
        self.parser.screen().mouse_protocol_mode()
    }

    pub fn mouse_encoding(&self) -> MouseProtocolEncoding {
        self.parser.screen().mouse_protocol_encoding()
    }

    pub fn bracketed_paste(&self) -> bool {
        self.parser.screen().bracketed_paste()
    }

    pub fn application_cursor(&self) -> bool {
        self.parser.screen().application_cursor()
    }

    pub fn start_selection(&mut self, row: u16, col: u16) {
        self.sel_start = Some((row, col));
        self.sel_end = Some((row, col));
        self.selecting = true;
    }

    pub fn update_selection(&mut self, row: u16, col: u16) {
        if self.selecting {
            self.sel_end = Some((row, col));
        }
    }

    pub fn finish_selection(&mut self) {
        self.selecting = false;
        if self.sel_start == self.sel_end {
            self.clear_selection();
        }
    }

    pub fn clear_selection(&mut self) {
        self.sel_start = None;
        self.sel_end = None;
        self.selecting = false;
    }

    pub fn selection_bounds(&self) -> Option<((u16, u16), (u16, u16))> {
        let start = self.sel_start?;
        let end = self.sel_end?;
        if start == end {
            return None;
        }
        if start <= end {
            Some((start, end))
        } else {
            Some((end, start))
        }
    }

    pub fn selection_text(&self) -> Option<String> {
        let ((row1, col1), (row2, col2)) = self.selection_bounds()?;
        let text = self
            .parser
            .screen()
            .contents_between(row1, col1, row2, col2);
        let text = text.trim_end_matches('\n').trim_end_matches('\r');
        if text.trim().is_empty() {
            None
        } else {
            Some(text.to_owned())
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.exit.is_none() {
            let _ = self.child.kill();
        }
    }
}

pub fn mouse_sequence(
    encoding: MouseProtocolEncoding,
    button: u8,
    x: u16,
    y: u16,
    release: bool,
) -> Vec<u8> {
    if encoding == MouseProtocolEncoding::Sgr {
        let terminator = if release { 'm' } else { 'M' };
        return format!(
            "\x1b[<{};{};{}{}",
            button,
            x.saturating_add(1),
            y.saturating_add(1),
            terminator
        )
        .into_bytes();
    }

    let mut out = vec![0x1b, b'[', b'M'];
    let button = if release { 3 } else { button };
    push_coord(&mut out, button, encoding == MouseProtocolEncoding::Utf8);
    push_coord(&mut out, x, encoding == MouseProtocolEncoding::Utf8);
    push_coord(&mut out, y, encoding == MouseProtocolEncoding::Utf8);
    out
}

fn push_coord(out: &mut Vec<u8>, value: u16, utf8: bool) {
    let value = value.min(223) as u8;
    let encoded = value.saturating_add(32);
    if utf8 {
        let ch = char::from_u32(encoded as u32).unwrap_or('?');
        let mut buffer = [0u8; 4];
        out.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
    } else {
        out.push(encoded);
    }
}
