use crate::config::Config;
use crate::terminal::{mouse_sequence, Session};
use crate::theme::{self, Theme, ThemeName};
use eframe::egui::{
    self, Align, Align2, Color32, FontFamily, FontId, Frame, Id, Key, Layout, Margin, Modifiers,
    Order, PointerButton, Pos2, Rect, Response, RichText, Rounding, Sense, Stroke, TextEdit, Ui,
    Vec2, ViewportCommand,
};
use std::collections::HashMap;
use std::path::PathBuf;
use vt100::{Color, MouseProtocolEncoding, MouseProtocolMode};

pub type PaneId = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitDir {
    Right,
    Down,
}

#[derive(Clone, Debug)]
pub enum PaneNode {
    Leaf(PaneId),
    Split {
        id: u64,
        dir: SplitDir,
        first: Box<PaneNode>,
        second: Box<PaneNode>,
    },
}

impl PaneNode {
    fn leaves(&self) -> Vec<PaneId> {
        match self {
            Self::Leaf(id) => vec![*id],
            Self::Split { first, second, .. } => {
                let mut leaves = first.leaves();
                leaves.extend(second.leaves());
                leaves
            }
        }
    }

    fn contains(&self, id: PaneId) -> bool {
        match self {
            Self::Leaf(pane) => *pane == id,
            Self::Split { first, second, .. } => first.contains(id) || second.contains(id),
        }
    }

    fn split(self, at: PaneId, new_pane: PaneId, split_id: u64, dir: SplitDir) -> Self {
        match self {
            Self::Leaf(pane) if pane == at => Self::Split {
                id: split_id,
                dir,
                first: Box::new(Self::Leaf(pane)),
                second: Box::new(Self::Leaf(new_pane)),
            },
            Self::Leaf(pane) => Self::Leaf(pane),
            Self::Split {
                id,
                dir: split_dir,
                first,
                second,
            } => Self::Split {
                id,
                dir: split_dir,
                first: Box::new(first.split(at, new_pane, split_id, dir)),
                second: Box::new(second.split(at, new_pane, split_id, dir)),
            },
        }
    }

    fn remove(self, id: PaneId) -> Option<Self> {
        match self {
            Self::Leaf(pane) if pane == id => None,
            Self::Leaf(pane) => Some(Self::Leaf(pane)),
            Self::Split {
                id: split_id,
                dir,
                first,
                second,
            } => {
                let first = if first.contains(id) {
                    first.remove(id)
                } else {
                    Some(*first)
                };
                let second = if second.contains(id) {
                    second.remove(id)
                } else {
                    Some(*second)
                };
                match (first, second) {
                    (Some(first), Some(second)) => Some(Self::Split {
                        id: split_id,
                        dir,
                        first: Box::new(first),
                        second: Box::new(second),
                    }),
                    (Some(only), None) | (None, Some(only)) => Some(only),
                    (None, None) => None,
                }
            }
        }
    }
}

pub struct Tab {
    id: u64,
    root: PaneNode,
    active: PaneId,
    ratios: HashMap<u64, f32>,
    title: String,
    bell: bool,
    exited: bool,
}

struct Toast {
    text: String,
    until: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActionId {
    NewTab,
    ClosePane,
    SplitRight,
    SplitDown,
    NextTab,
    PrevTab,
    NextPane,
    PrevPane,
    Copy,
    Paste,
    Restart,
    Theme,
    Settings,
    About,
}

struct PaletteAction {
    id: ActionId,
    label: &'static str,
    hint: &'static str,
    keywords: &'static str,
}

const ACTIONS: &[PaletteAction] = &[
    PaletteAction {
        id: ActionId::NewTab,
        label: "New tab",
        hint: "Ctrl+Shift+T",
        keywords: "open shell terminal",
    },
    PaletteAction {
        id: ActionId::SplitRight,
        label: "Split pane right",
        hint: "Ctrl+Shift+D",
        keywords: "vertical divide",
    },
    PaletteAction {
        id: ActionId::SplitDown,
        label: "Split pane down",
        hint: "Ctrl+Shift+E",
        keywords: "horizontal divide",
    },
    PaletteAction {
        id: ActionId::ClosePane,
        label: "Close pane",
        hint: "Ctrl+Shift+W",
        keywords: "kill exit",
    },
    PaletteAction {
        id: ActionId::NextTab,
        label: "Next tab",
        hint: "Ctrl+Tab",
        keywords: "switch",
    },
    PaletteAction {
        id: ActionId::PrevTab,
        label: "Previous tab",
        hint: "Ctrl+Shift+Tab",
        keywords: "switch",
    },
    PaletteAction {
        id: ActionId::NextPane,
        label: "Next pane",
        hint: "Ctrl+Shift+→",
        keywords: "switch focus",
    },
    PaletteAction {
        id: ActionId::PrevPane,
        label: "Previous pane",
        hint: "Ctrl+Shift+←",
        keywords: "switch focus",
    },
    PaletteAction {
        id: ActionId::Copy,
        label: "Copy selection",
        hint: "Ctrl+Shift+C",
        keywords: "clipboard",
    },
    PaletteAction {
        id: ActionId::Paste,
        label: "Paste from clipboard",
        hint: "Ctrl+Shift+V",
        keywords: "clipboard",
    },
    PaletteAction {
        id: ActionId::Restart,
        label: "Restart this pane",
        hint: "Ctrl+Shift+R",
        keywords: "shell respawn",
    },
    PaletteAction {
        id: ActionId::Theme,
        label: "Cycle theme",
        hint: "Fern · Paper · Midnight · Ember",
        keywords: "colors appearance",
    },
    PaletteAction {
        id: ActionId::Settings,
        label: "Open settings",
        hint: "Ctrl+,",
        keywords: "preferences config",
    },
    PaletteAction {
        id: ActionId::About,
        label: "About TerminalF",
        hint: "LinuxFern",
        keywords: "version help",
    },
];

#[derive(Clone, Copy)]
enum Cmd {
    NewTab,
    ClosePane,
    SplitRight,
    SplitDown,
    NextTab,
    PrevTab,
    SelectTab(usize),
    NextPane,
    PrevPane,
    Palette,
    Settings,
    FontBigger,
    FontSmaller,
    FontReset,
    Restart,
    Fullscreen,
}

enum TitleAction {
    NewTab,
    CloseTab(usize),
    SelectTab(usize),
    Minimize,
    ToggleMaximize,
    CloseWindow,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WinControl {
    Minimize,
    Maximize,
    Close,
}

pub struct TerminalApp {
    ctx: egui::Context,
    config: Config,
    theme: Theme,
    tabs: Vec<Tab>,
    sessions: HashMap<PaneId, Session>,
    active_tab: usize,
    next_pane: PaneId,
    next_tab: u64,
    next_split: u64,
    show_palette: bool,
    palette_query: String,
    palette_sel: usize,
    palette_focus: bool,
    show_settings: bool,
    toast: Option<Toast>,
    last_window_title: String,
    last_mouse_cell: Option<(u16, u16)>,
}

impl TerminalApp {
    pub fn new(cc: &eframe::CreationContext<'_>, config: Config) -> Self {
        install_fonts(&cc.egui_ctx);
        let theme = Theme::from_key(&config.theme);
        theme::apply_style(&cc.egui_ctx, &theme, config.font_size);

        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            config,
            theme,
            tabs: Vec::new(),
            sessions: HashMap::new(),
            active_tab: 0,
            next_pane: 1,
            next_tab: 1,
            next_split: 1,
            show_palette: false,
            palette_query: String::new(),
            palette_sel: 0,
            palette_focus: false,
            show_settings: false,
            toast: None,
            last_window_title: String::new(),
            last_mouse_cell: None,
        };
        app.new_tab();
        app
    }

    fn apply_config(&mut self) {
        self.config.clamp();
        self.theme = Theme::from_key(&self.config.theme);
        theme::apply_style(&self.ctx, &self.theme, self.config.font_size);
        self.ctx.request_repaint();
    }

    fn toast(&mut self, text: impl Into<String>) {
        let now = self.ctx.input(|input| input.time);
        self.toast = Some(Toast {
            text: text.into(),
            until: now + 2.6,
        });
    }

    fn spawn_session(&mut self, pane_id: PaneId) {
        let shell = self.config.resolved_shell();
        match Session::spawn(&shell, 24, 80, self.config.scrollback, self.ctx.clone()) {
            Ok(session) => {
                self.sessions.insert(pane_id, session);
            }
            Err(error) => self.toast(error),
        }
    }

    fn new_tab(&mut self) {
        let pane_id = self.next_pane;
        self.next_pane += 1;
        let tab_id = self.next_tab;
        self.next_tab += 1;

        self.spawn_session(pane_id);
        self.tabs.push(Tab {
            id: tab_id,
            root: PaneNode::Leaf(pane_id),
            active: pane_id,
            ratios: HashMap::new(),
            title: "Terminal".to_owned(),
            bell: false,
            exited: false,
        });
        self.active_tab = self.tabs.len() - 1;
        self.ctx.request_repaint();
    }

    fn active_pane_id(&self) -> Option<PaneId> {
        self.tabs.get(self.active_tab).map(|tab| tab.active)
    }

    fn set_active_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.active_tab = index;
        let leaves = self.tabs[index].root.leaves();
        for pane in leaves {
            if let Some(session) = self.sessions.get_mut(&pane) {
                session.clear_bell();
            }
        }
        self.tabs[index].bell = false;
        self.ctx.request_repaint();
    }

    fn set_active_pane(&mut self, pane: PaneId) {
        for (index, tab) in self.tabs.iter_mut().enumerate() {
            if !tab.root.contains(pane) {
                continue;
            }
            self.active_tab = index;
            tab.active = pane;
            for id in tab.root.leaves() {
                if let Some(session) = self.sessions.get_mut(&id) {
                    session.clear_bell();
                }
            }
            tab.bell = false;
            break;
        }
        self.ctx.request_repaint();
    }

    fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(index);
        for pane in tab.root.leaves() {
            self.sessions.remove(&pane);
        }
        if self.tabs.is_empty() {
            self.active_tab = 0;
        } else {
            if self.active_tab > index {
                self.active_tab -= 1;
            }
            if self.active_tab >= self.tabs.len() {
                self.active_tab = self.tabs.len() - 1;
            }
        }
        self.ctx.request_repaint();
    }

    fn close_active_pane(&mut self) {
        let Some(tab_index) = self.tabs.get(self.active_tab).map(|_| self.active_tab) else {
            return;
        };
        if self.tabs[tab_index].root.leaves().len() <= 1 {
            self.close_tab(tab_index);
            return;
        }
        let active = self.tabs[tab_index].active;
        let root = self.tabs[tab_index].root.clone();
        if let Some(root) = root.remove(active) {
            let leaves = root.leaves();
            self.tabs[tab_index].root = root;
            if let Some(first) = leaves.first() {
                self.tabs[tab_index].active = *first;
            }
            self.sessions.remove(&active);
        }
        self.ctx.request_repaint();
    }

    fn split_active(&mut self, dir: SplitDir) {
        let Some(tab_index) = self.tabs.get(self.active_tab).map(|_| self.active_tab) else {
            return;
        };
        let active = self.tabs[tab_index].active;
        let new_pane = self.next_pane;
        self.next_pane += 1;
        let split_id = self.next_split;
        self.next_split += 1;

        self.spawn_session(new_pane);
        let root = self.tabs[tab_index].root.clone();
        self.tabs[tab_index].root = root.split(active, new_pane, split_id, dir);
        self.tabs[tab_index].ratios.insert(split_id, 0.5);
        self.tabs[tab_index].active = new_pane;
        self.ctx.request_repaint();
    }

    fn next_tab(&mut self, delta: isize) {
        if self.tabs.is_empty() {
            return;
        }
        let next = (self.active_tab as isize + delta).rem_euclid(self.tabs.len() as isize) as usize;
        self.set_active_tab(next);
    }

    fn next_pane(&mut self, delta: isize) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let leaves = tab.root.leaves();
        if leaves.len() < 2 {
            return;
        }
        let current = leaves
            .iter()
            .position(|pane| *pane == tab.active)
            .unwrap_or(0);
        let next = (current as isize + delta).rem_euclid(leaves.len() as isize) as usize;
        self.tabs[self.active_tab].active = leaves[next];
        self.ctx.request_repaint();
    }

    fn restart_active(&mut self) {
        let Some(pane) = self.active_pane_id() else {
            return;
        };
        self.sessions.remove(&pane);
        self.spawn_session(pane);
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.exited = false;
            tab.bell = false;
        }
        self.ctx.request_repaint();
    }

    fn copy_selection(&mut self) {
        let text = self
            .active_pane_id()
            .and_then(|pane| self.sessions.get(&pane))
            .and_then(|session| session.selection_text());
        if let Some(text) = text {
            let count = text.chars().count();
            self.ctx.copy_text(text);
            self.toast(format!("Copied {count} characters"));
        }
    }

    fn poll_sessions(&mut self) {
        for session in self.sessions.values_mut() {
            session.poll();
        }

        for (index, tab) in self.tabs.iter_mut().enumerate() {
            let mut bell = false;
            let mut exited = false;
            let mut title = None;
            for pane in tab.root.leaves() {
                if let Some(session) = self.sessions.get(&pane) {
                    bell |= session.bell;
                    exited |= session.exit.is_some();
                    if title.is_none() && !session.title.is_empty() {
                        title = Some(session.title.clone());
                    }
                }
            }
            if index == self.active_tab {
                bell = false;
                for pane in tab.root.leaves() {
                    if let Some(session) = self.sessions.get_mut(&pane) {
                        session.clear_bell();
                    }
                }
            }
            tab.bell = bell;
            tab.exited = exited;
            if let Some(title) = title {
                tab.title = title;
            }
        }

        if let Some(tab) = self.tabs.get(self.active_tab) {
            let title = format!("{} — TerminalF", tab.title);
            if title != self.last_window_title {
                self.last_window_title = title.clone();
                self.ctx.send_viewport_cmd(ViewportCommand::Title(title));
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.show_palette || self.show_settings {
            return;
        }

        let mut command = None;
        ctx.input_mut(|input| {
            if input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::T) {
                command = Some(Cmd::NewTab);
            } else if input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::W) {
                command = Some(Cmd::ClosePane);
            } else if input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::D) {
                command = Some(Cmd::SplitRight);
            } else if input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::E) {
                command = Some(Cmd::SplitDown);
            } else if input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::P) {
                command = Some(Cmd::Palette);
            } else if input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::R) {
                command = Some(Cmd::Restart);
            } else if input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab) {
                command = Some(Cmd::PrevTab);
            } else if input.consume_key(Modifiers::CTRL, Key::Tab) {
                command = Some(Cmd::NextTab);
            } else if input.consume_key(Modifiers::CTRL, Key::Comma) {
                command = Some(Cmd::Settings);
            } else if input.consume_key(Modifiers::CTRL, Key::Plus)
                || input.consume_key(Modifiers::CTRL, Key::Equals)
            {
                command = Some(Cmd::FontBigger);
            } else if input.consume_key(Modifiers::CTRL, Key::Minus) {
                command = Some(Cmd::FontSmaller);
            } else if input.consume_key(Modifiers::CTRL, Key::Num0) {
                command = Some(Cmd::FontReset);
            } else if input.consume_key(Modifiers::NONE, Key::F11) {
                command = Some(Cmd::Fullscreen);
            } else if input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::ArrowRight)
                || input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::ArrowDown)
            {
                command = Some(Cmd::NextPane);
            } else if input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::ArrowLeft)
                || input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::ArrowUp)
            {
                command = Some(Cmd::PrevPane);
            } else {
                let keys = [
                    Key::Num1,
                    Key::Num2,
                    Key::Num3,
                    Key::Num4,
                    Key::Num5,
                    Key::Num6,
                    Key::Num7,
                    Key::Num8,
                    Key::Num9,
                ];
                for (index, key) in keys.iter().enumerate() {
                    if input.consume_key(Modifiers::CTRL, *key) {
                        command = Some(Cmd::SelectTab(index));
                        break;
                    }
                }
            }
        });

        if let Some(command) = command {
            self.run_command(ctx, command);
        }
    }

    fn run_command(&mut self, ctx: &egui::Context, command: Cmd) {
        match command {
            Cmd::NewTab => self.new_tab(),
            Cmd::ClosePane => self.close_active_pane(),
            Cmd::SplitRight => self.split_active(SplitDir::Right),
            Cmd::SplitDown => self.split_active(SplitDir::Down),
            Cmd::NextTab => self.next_tab(1),
            Cmd::PrevTab => self.next_tab(-1),
            Cmd::SelectTab(index) => self.set_active_tab(index),
            Cmd::NextPane => self.next_pane(1),
            Cmd::PrevPane => self.next_pane(-1),
            Cmd::Palette => {
                self.show_palette = true;
                self.palette_query.clear();
                self.palette_sel = 0;
                self.palette_focus = true;
            }
            Cmd::Settings => self.show_settings = true,
            Cmd::FontBigger => {
                self.config.font_size = (self.config.font_size + 1.0).min(28.0);
                self.apply_config();
                self.config.save();
            }
            Cmd::FontSmaller => {
                self.config.font_size = (self.config.font_size - 1.0).max(9.0);
                self.apply_config();
                self.config.save();
            }
            Cmd::FontReset => {
                self.config.font_size = 14.0;
                self.apply_config();
                self.config.save();
            }
            Cmd::Restart => self.restart_active(),
            Cmd::Fullscreen => {
                let fullscreen = ctx.input(|input| input.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen));
            }
        }
    }

    fn handle_terminal_input(&mut self, ctx: &egui::Context) {
        if self.show_palette || self.show_settings {
            return;
        }
        let Some(pane) = self.active_pane_id() else {
            return;
        };
        let events = ctx.input(|input| input.events.clone());
        let current = ctx.input(|input| input.modifiers);

        let mut bytes = Vec::new();
        let mut copy_request = None;
        let Some(session) = self.sessions.get_mut(&pane) else {
            return;
        };
        let application_cursor = session.application_cursor();

        for event in events {
            match event {
                egui::Event::Text(text) => {
                    if (current.ctrl || current.command) && !current.alt {
                        continue;
                    }
                    bytes.extend_from_slice(text.as_bytes());
                }
                egui::Event::Paste(text) => {
                    let text = text.replace("\r\n", "\n").replace('\n', "\r");
                    if session.bracketed_paste() {
                        bytes.extend_from_slice(b"\x1b[200~");
                        bytes.extend_from_slice(text.as_bytes());
                        bytes.extend_from_slice(b"\x1b[201~");
                    } else {
                        bytes.extend_from_slice(text.as_bytes());
                    }
                }
                egui::Event::Copy => {
                    if current.shift {
                        if let Some(text) = session.selection_text() {
                            copy_request = Some(text);
                        }
                    } else {
                        bytes.push(0x03);
                    }
                }
                egui::Event::Cut => bytes.push(0x18),
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    if let Some(sequence) = encode_key(key, modifiers, application_cursor) {
                        bytes.extend_from_slice(&sequence);
                    }
                }
                _ => {}
            }
        }

        if let Some(text) = copy_request {
            ctx.copy_text(text);
        }
        if !bytes.is_empty() {
            session.write_bytes(&bytes);
            session.scroll_to_bottom();
            session.clear_selection();
        }
    }

    fn title_bar(&mut self, ctx: &egui::Context) {
        let theme = self.theme;
        let active_tab = self.active_tab;
        let tab_meta: Vec<(u64, String, bool, bool)> = self
            .tabs
            .iter()
            .map(|tab| (tab.id, tab.title.clone(), tab.bell, tab.exited))
            .collect();
        let mut action = None;

        egui::TopBottomPanel::top("terminal-f-chrome")
            .exact_height(34.0)
            .frame(Frame::none().fill(theme.panel))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let painter = ui.painter();
                painter.rect_filled(rect, 0.0, theme.panel);
                painter.line_segment(
                    [
                        Pos2::new(rect.left(), rect.bottom() - 0.5),
                        Pos2::new(rect.right(), rect.bottom() - 0.5),
                    ],
                    Stroke::new(1.0_f32, theme.border),
                );

                let controls_width = 90.0;
                let controls_left = rect.right() - controls_width - 4.0;
                let mid_y = rect.center().y;
                let mut x = rect.left() + 9.0;

                let fern = Rect::from_center_size(Pos2::new(x + 9.0, mid_y), Vec2::splat(20.0));
                theme::paint_fern(painter, fern.shrink(3.0), theme.accent, 1.25);
                x += 26.0;

                let tab_font = FontId::proportional(12.5);
                let min_tab = if rect.width() < 640.0 { 72.0 } else { 86.0 };
                let mut widths: Vec<f32> = tab_meta
                    .iter()
                    .map(|(_, title, _, _)| {
                        let galley =
                            painter.layout_no_wrap(title.clone(), tab_font.clone(), theme.text);
                        (galley.size().x + 40.0).clamp(min_tab, 200.0)
                    })
                    .collect();

                let gap = 4.0;
                let plus_width = 26.0;
                let available = (controls_left - x - plus_width - 6.0).max(44.0);
                let mut total =
                    widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
                while total > available {
                    let mut widest = None;
                    let mut widest_width = min_tab;
                    for (index, width) in widths.iter().enumerate() {
                        if *width > widest_width {
                            widest_width = *width;
                            widest = Some(index);
                        }
                    }
                    let Some(index) = widest else {
                        break;
                    };
                    widths[index] -= 4.0;
                    total -= 4.0;
                }

                let mut shown = widths.len();
                loop {
                    let used = widths[..shown].iter().sum::<f32>()
                        + gap * shown.saturating_sub(1) as f32
                        + if shown < widths.len() { 44.0 } else { 0.0 };
                    if used <= available || shown <= 1 {
                        break;
                    }
                    shown -= 1;
                }

                let start = if active_tab >= shown && shown > 0 {
                    (active_tab + 1 - shown).min(widths.len().saturating_sub(shown))
                } else {
                    0
                };

                for index in start..(start + shown).min(tab_meta.len()) {
                    let width = widths[index];
                    let tab_rect =
                        Rect::from_min_size(Pos2::new(x, rect.top() + 4.0), Vec2::new(width, 26.0));
                    let response = ui.interact(
                        tab_rect,
                        Id::new(("terminal-f-tab", tab_meta[index].0)),
                        Sense::click_and_drag(),
                    );
                    let active = index == active_tab;
                    let fill = if active {
                        theme.bg
                    } else if response.hovered() {
                        theme.panel_hi
                    } else {
                        Color32::TRANSPARENT
                    };
                    painter.rect_filled(tab_rect, Rounding::same(6.0), fill);
                    if active {
                        painter.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(tab_rect.left() + 8.0, tab_rect.bottom() - 2.0),
                                Vec2::new((tab_rect.width() - 16.0).max(0.0), 2.0),
                            ),
                            Rounding::same(1.0),
                            theme.accent,
                        );
                    }

                    let dot = if tab_meta[index].3 {
                        theme.red
                    } else if tab_meta[index].2 {
                        theme.amber
                    } else if active {
                        theme.accent
                    } else {
                        theme.muted
                    };
                    painter.circle_filled(Pos2::new(tab_rect.left() + 12.0, mid_y), 2.6, dot);

                    let title = truncate_text(
                        painter,
                        &tab_meta[index].1,
                        &tab_font,
                        (tab_rect.width() - 40.0).max(8.0),
                    );
                    painter.text(
                        Pos2::new(tab_rect.left() + 21.0, mid_y),
                        Align2::LEFT_CENTER,
                        title,
                        tab_font.clone(),
                        if active { theme.text } else { theme.muted },
                    );

                    let close_rect = Rect::from_center_size(
                        Pos2::new(tab_rect.right() - 13.0, mid_y),
                        Vec2::splat(18.0),
                    );
                    let close_response = ui.interact(
                        close_rect,
                        Id::new(("terminal-f-tab-close", tab_meta[index].0)),
                        Sense::click(),
                    );
                    if close_response.hovered() {
                        painter.rect_filled(close_rect, Rounding::same(4.0), theme.panel_hi);
                    }
                    let close_color = if close_response.hovered() {
                        theme.text
                    } else {
                        theme.muted
                    };
                    let s = 2.6;
                    painter.line_segment(
                        [
                            Pos2::new(close_rect.center().x - s, close_rect.center().y - s),
                            Pos2::new(close_rect.center().x + s, close_rect.center().y + s),
                        ],
                        Stroke::new(1.2_f32, close_color),
                    );
                    painter.line_segment(
                        [
                            Pos2::new(close_rect.center().x + s, close_rect.center().y - s),
                            Pos2::new(close_rect.center().x - s, close_rect.center().y + s),
                        ],
                        Stroke::new(1.2_f32, close_color),
                    );

                    if close_response.clicked() {
                        action = Some(TitleAction::CloseTab(index));
                    } else if response.clicked() {
                        action = Some(TitleAction::SelectTab(index));
                    } else if response.middle_clicked() {
                        action = Some(TitleAction::CloseTab(index));
                    }

                    if response.drag_started() {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    if response.double_clicked() {
                        action = Some(TitleAction::ToggleMaximize);
                    }

                    x += width + gap;
                }

                if shown < widths.len() {
                    let chip =
                        Rect::from_min_size(Pos2::new(x, rect.top() + 4.0), Vec2::new(40.0, 26.0));
                    let response =
                        ui.interact(chip, Id::new("terminal-f-tab-overflow"), Sense::click());
                    if response.hovered() {
                        painter.rect_filled(chip, Rounding::same(6.0), theme.panel_hi);
                    }
                    painter.text(
                        chip.center(),
                        Align2::CENTER_CENTER,
                        format!("+{}", widths.len() - shown),
                        FontId::proportional(11.0),
                        theme.muted,
                    );
                    if response.clicked() {
                        action = Some(TitleAction::SelectTab((active_tab + 1) % tab_meta.len()));
                    }
                    x += 44.0;
                }

                let plus_rect = Rect::from_center_size(
                    Pos2::new((x + 13.0).min(controls_left - 14.0), mid_y),
                    Vec2::splat(24.0),
                );
                let plus_response =
                    ui.interact(plus_rect, Id::new("terminal-f-new-tab"), Sense::click());
                if plus_response.hovered() {
                    painter.rect_filled(plus_rect, Rounding::same(5.0), theme.panel_hi);
                }
                paint_plus(
                    painter,
                    plus_rect,
                    if plus_response.hovered() {
                        theme.text
                    } else {
                        theme.muted
                    },
                );
                if plus_response.clicked() {
                    action = Some(TitleAction::NewTab);
                }

                let drag_left = (plus_rect.right() + 6.0).min(controls_left);
                if controls_left > drag_left {
                    let drag_rect = Rect::from_min_max(
                        Pos2::new(drag_left, rect.top()),
                        Pos2::new(controls_left, rect.bottom()),
                    );
                    let response = ui.interact(
                        drag_rect,
                        Id::new("terminal-f-title-drag"),
                        Sense::click_and_drag(),
                    );
                    if response.drag_started() {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    if response.double_clicked() {
                        action = Some(TitleAction::ToggleMaximize);
                    }
                }

                let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));
                for (index, control) in [
                    WinControl::Minimize,
                    WinControl::Maximize,
                    WinControl::Close,
                ]
                .iter()
                .enumerate()
                {
                    let control_rect = Rect::from_center_size(
                        Pos2::new(controls_left + 30.0 * index as f32 + 15.0, mid_y),
                        Vec2::new(28.0, 24.0),
                    );
                    let response = ui.interact(
                        control_rect,
                        Id::new(("terminal-f-window", index)),
                        Sense::click(),
                    );
                    let close = *control == WinControl::Close;
                    let fill = if response.hovered() && close {
                        theme.red
                    } else if response.hovered() {
                        theme.panel_hi
                    } else {
                        Color32::TRANSPARENT
                    };
                    painter.rect_filled(control_rect, Rounding::same(5.0), fill);
                    let icon = if response.hovered() && close {
                        Color32::WHITE
                    } else if response.hovered() {
                        theme.text
                    } else {
                        theme.muted
                    };
                    paint_window_control(painter, control_rect, *control, icon, maximized);
                    if response.clicked() {
                        action = Some(match control {
                            WinControl::Minimize => TitleAction::Minimize,
                            WinControl::Maximize => TitleAction::ToggleMaximize,
                            WinControl::Close => TitleAction::CloseWindow,
                        });
                    }
                }
            });

        match action {
            Some(TitleAction::NewTab) => self.new_tab(),
            Some(TitleAction::CloseTab(index)) => self.close_tab(index),
            Some(TitleAction::SelectTab(index)) => self.set_active_tab(index),
            Some(TitleAction::Minimize) => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
            Some(TitleAction::ToggleMaximize) => {
                let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
            }
            Some(TitleAction::CloseWindow) => ctx.send_viewport_cmd(ViewportCommand::Close),
            None => {}
        }
    }

    fn render_central(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(Frame::none().fill(self.theme.bg))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                if self.tabs.is_empty() {
                    self.empty_state(ui, rect);
                    return;
                }
                if self.active_tab >= self.tabs.len() {
                    self.active_tab = 0;
                }
                let root = self.tabs[self.active_tab].root.clone();
                let only = root.leaves().len() == 1;
                self.render_tree(ui, &root, rect, only);
            });
    }

    fn render_tree(&mut self, ui: &mut Ui, node: &PaneNode, rect: Rect, only: bool) {
        match node {
            PaneNode::Leaf(pane) => {
                let focused = self.active_pane_id() == Some(*pane);
                self.render_pane(ui, *pane, rect, focused, !only);
            }
            PaneNode::Split {
                id,
                dir,
                first,
                second,
            } => {
                let ratio = self
                    .tabs
                    .get(self.active_tab)
                    .and_then(|tab| tab.ratios.get(id))
                    .copied()
                    .unwrap_or(0.5);
                let (first_rect, second_rect, divider) = split_rects(rect, *dir, ratio);
                self.render_tree(ui, first, first_rect, false);

                let response = ui.interact(
                    divider.expand(3.0),
                    Id::new(("terminal-f-split", *id)),
                    Sense::drag(),
                );
                if response.hovered() || response.dragged() {
                    ui.ctx().set_cursor_icon(match dir {
                        SplitDir::Right => egui::CursorIcon::ResizeHorizontal,
                        SplitDir::Down => egui::CursorIcon::ResizeVertical,
                    });
                }
                if response.dragged() {
                    if let Some(position) = response.interact_pointer_pos() {
                        let new_ratio = match dir {
                            SplitDir::Right => (position.x - rect.left()) / rect.width().max(1.0),
                            SplitDir::Down => (position.y - rect.top()) / rect.height().max(1.0),
                        };
                        self.set_split_ratio(*id, new_ratio);
                    }
                }
                let color = if response.hovered() || response.dragged() {
                    self.theme.accent
                } else {
                    self.theme.border
                };
                ui.painter().rect_filled(divider, 0.0, color);

                self.render_tree(ui, second, second_rect, false);
            }
        }
    }

    fn set_split_ratio(&mut self, split_id: u64, ratio: f32) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.ratios.insert(split_id, ratio.clamp(0.15, 0.85));
            self.ctx.request_repaint();
        }
    }

    fn render_pane(
        &mut self,
        ui: &mut Ui,
        pane: PaneId,
        rect: Rect,
        focused: bool,
        bordered: bool,
    ) {
        let theme = self.theme;
        let font = FontId::monospace(self.config.font_size);
        let (cell_width, row_height) = ui.ctx().fonts(|fonts| {
            (
                fonts.glyph_width(&font, ' ').max(1.0),
                fonts.row_height(&font).max(1.0),
            )
        });
        let padding = self.config.padding;
        let inner = rect.shrink(padding);
        let cols = ((inner.width() / cell_width).floor() as i32).max(2) as u16;
        let rows = ((inner.height() / row_height).floor() as i32).max(1) as u16;

        if let Some(session) = self.sessions.get_mut(&pane) {
            session.poll();
            session.resize(
                rows,
                cols,
                (cell_width * cols as f32).min(u16::MAX as f32) as u16,
                (row_height * rows as f32).min(u16::MAX as f32) as u16,
            );
        }

        let response = ui.interact(
            rect,
            Id::new(("terminal-f-pane", pane)),
            Sense::click_and_drag(),
        );
        if response.hovered() && ui.input(|input| input.pointer.primary_pressed()) {
            self.set_active_pane(pane);
        }
        self.handle_pane_pointer(
            ui, &response, rect, pane, inner.min, cell_width, row_height, rows, cols,
        );

        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, 0.0, theme.bg);

        if let Some(session) = self.sessions.get(&pane) {
            self.paint_session(
                ui, &painter, session, rect, inner, cell_width, row_height, rows, cols, focused,
            );
        } else {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Unable to start the shell",
                FontId::proportional(13.0),
                theme.muted,
            );
            painter.text(
                rect.center() + Vec2::new(0.0, 20.0),
                Align2::CENTER_CENTER,
                "Check the shell path in Settings (Ctrl+,)",
                FontId::proportional(11.0),
                theme.faint,
            );
        }

        if bordered {
            let stroke = if focused {
                Stroke::new(1.0_f32, theme.accent.gamma_multiply(0.7))
            } else {
                Stroke::new(1.0_f32, theme.border)
            };
            painter.rect_stroke(rect.shrink(0.5), 0.0, stroke);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_session(
        &self,
        ui: &Ui,
        painter: &egui::Painter,
        session: &Session,
        rect: Rect,
        inner: Rect,
        cell_width: f32,
        row_height: f32,
        rows: u16,
        cols: u16,
        focused: bool,
    ) {
        let theme = self.theme;
        let font = FontId::monospace(self.config.font_size);
        let screen = session.screen();
        let (screen_rows, screen_cols) = screen.size();
        let rows = rows.min(screen_rows);
        let cols = cols.min(screen_cols);
        let selection = session.selection_bounds();

        for row in 0..rows {
            let y = inner.min.y + row as f32 * row_height;

            let mut bg_run: Option<(u16, Color32)> = None;
            for col in 0..cols {
                let Some(cell) = screen.cell(row, col) else {
                    continue;
                };
                let (_, mut bg) = cell_colors(cell, &theme);
                if is_selected(selection, row, col) {
                    bg = theme.selection;
                }
                if bg == theme.bg {
                    if let Some((start, color)) = bg_run.take() {
                        paint_bg(
                            painter,
                            inner.min.x,
                            y,
                            start,
                            col,
                            cell_width,
                            row_height,
                            color,
                        );
                    }
                } else {
                    match bg_run {
                        Some((_, color)) if color == bg => {}
                        Some((start, color)) => {
                            paint_bg(
                                painter,
                                inner.min.x,
                                y,
                                start,
                                col,
                                cell_width,
                                row_height,
                                color,
                            );
                            bg_run = Some((col, bg));
                        }
                        None => bg_run = Some((col, bg)),
                    }
                }
            }
            if let Some((start, color)) = bg_run {
                paint_bg(
                    painter,
                    inner.min.x,
                    y,
                    start,
                    cols,
                    cell_width,
                    row_height,
                    color,
                );
            }

            let mut run = String::new();
            let mut run_start = 0u16;
            let mut run_color = theme.text;
            let mut run_bold = false;

            for col in 0..cols {
                let Some(cell) = screen.cell(row, col) else {
                    if !run.is_empty() {
                        draw_run(
                            painter,
                            inner.min.x + run_start as f32 * cell_width,
                            y + row_height * 0.5,
                            &run,
                            &font,
                            run_color,
                            run_bold,
                        );
                        run.clear();
                    }
                    continue;
                };

                if cell.is_wide_continuation() {
                    continue;
                }

                let (mut color, _) = cell_colors(cell, &theme);
                if cell.bold() {
                    color = color.gamma_multiply(1.12);
                }
                let bold = cell.bold();
                let content = cell.contents();
                if content.is_empty() {
                    if !run.is_empty() {
                        draw_run(
                            painter,
                            inner.min.x + run_start as f32 * cell_width,
                            y + row_height * 0.5,
                            &run,
                            &font,
                            run_color,
                            run_bold,
                        );
                        run.clear();
                    }
                    continue;
                }

                let simple_ascii = content.len() == 1
                    && content.as_bytes()[0] >= 0x20
                    && content.as_bytes()[0] < 0x7f;
                if simple_ascii {
                    if run.is_empty() {
                        run_start = col;
                        run_color = color;
                        run_bold = bold;
                    } else if color != run_color || bold != run_bold {
                        draw_run(
                            painter,
                            inner.min.x + run_start as f32 * cell_width,
                            y + row_height * 0.5,
                            &run,
                            &font,
                            run_color,
                            run_bold,
                        );
                        run.clear();
                        run_start = col;
                        run_color = color;
                        run_bold = bold;
                    }
                    run.push_str(&content);
                } else {
                    if !run.is_empty() {
                        draw_run(
                            painter,
                            inner.min.x + run_start as f32 * cell_width,
                            y + row_height * 0.5,
                            &run,
                            &font,
                            run_color,
                            run_bold,
                        );
                        run.clear();
                    }
                    draw_run(
                        painter,
                        inner.min.x + col as f32 * cell_width,
                        y + row_height * 0.5,
                        &content,
                        &font,
                        color,
                        bold,
                    );
                }

                if cell.underline() {
                    painter.line_segment(
                        [
                            Pos2::new(inner.min.x + col as f32 * cell_width, y + row_height - 1.5),
                            Pos2::new(
                                inner.min.x + (col + 1) as f32 * cell_width,
                                y + row_height - 1.5,
                            ),
                        ],
                        Stroke::new(1.0_f32, color),
                    );
                }
            }
            if !run.is_empty() {
                draw_run(
                    painter,
                    inner.min.x + run_start as f32 * cell_width,
                    y + row_height * 0.5,
                    &run,
                    &font,
                    run_color,
                    run_bold,
                );
            }
        }

        let scrolled = screen.scrollback();
        if focused
            && scrolled == 0
            && !screen.hide_cursor()
            && session.exit.is_none()
            && cursor_visible(ui, self.config.cursor_blink)
        {
            let (row, col) = screen.cursor_position();
            if row < rows && col < cols {
                let x = inner.min.x + col as f32 * cell_width;
                let y = inner.min.y + row as f32 * row_height;
                match self.config.cursor_style.as_str() {
                    "bar" => {
                        painter.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(x, y + row_height * 0.12),
                                Vec2::new(2.0, row_height * 0.76),
                            ),
                            1.0,
                            theme.accent,
                        );
                    }
                    "underline" => {
                        painter.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(x, y + row_height - 2.0),
                                Vec2::new(cell_width, 2.0),
                            ),
                            0.0,
                            theme.accent,
                        );
                    }
                    _ => {
                        painter.rect_filled(
                            Rect::from_min_size(Pos2::new(x, y), Vec2::new(cell_width, row_height)),
                            1.0,
                            theme.accent.gamma_multiply(0.72),
                        );
                        if let Some(cell) = screen.cell(row, col) {
                            let content = cell.contents();
                            if !content.is_empty() {
                                painter.text(
                                    Pos2::new(x, y + row_height * 0.5),
                                    Align2::LEFT_CENTER,
                                    content,
                                    font.clone(),
                                    theme.bg,
                                );
                            }
                        }
                    }
                }
            }
        }

        if scrolled > 0 {
            let label = format!("↑ {scrolled}");
            let pill = Rect::from_center_size(
                Pos2::new(inner.center().x, rect.top() + 14.0),
                Vec2::new(58.0, 18.0),
            );
            painter.rect_filled(pill, Rounding::same(6.0), theme.panel_hi);
            painter.text(
                pill.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(10.0),
                theme.muted,
            );
        }

        let max_scroll = session.max_scrollback;
        if max_scroll > 0 {
            let track = Rect::from_min_max(
                Pos2::new(rect.right() - 5.0, inner.top()),
                Pos2::new(rect.right() - 1.0, inner.bottom()),
            );
            painter.rect_filled(track, 2.0, theme.panel);
            let fraction = scrolled as f32 / max_scroll as f32;
            let thumb_height = (track.height()
                * (rows as f32 / (max_scroll + rows as usize) as f32))
                .max(18.0)
                .min(track.height());
            let thumb_y =
                track.bottom() - thumb_height - (track.height() - thumb_height) * fraction.min(1.0);
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(track.left(), thumb_y),
                    Vec2::new(track.width(), thumb_height),
                ),
                2.0,
                theme.muted,
            );
        }

        if let Some(code) = session.exit_code() {
            let message = format!("process exited ({code})  ·  Ctrl+Shift+R restarts");
            let width = (message.chars().count() as f32 * 6.0 + 18.0).min(inner.width());
            let pill = Rect::from_min_size(
                Pos2::new(inner.left() + 4.0, rect.bottom() - 30.0),
                Vec2::new(width, 20.0),
            );
            painter.rect_filled(pill, Rounding::same(6.0), theme.panel_hi);
            painter.rect_stroke(
                pill,
                Rounding::same(6.0),
                Stroke::new(1.0_f32, theme.border),
            );
            painter.text(
                pill.center(),
                Align2::CENTER_CENTER,
                message,
                FontId::proportional(10.0),
                theme.amber,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_pane_pointer(
        &mut self,
        ui: &Ui,
        response: &Response,
        rect: Rect,
        pane: PaneId,
        origin: Pos2,
        cell_width: f32,
        row_height: f32,
        rows: u16,
        cols: u16,
    ) {
        let (mode, encoding) = self
            .sessions
            .get(&pane)
            .map(|session| (session.mouse_mode(), session.mouse_encoding()))
            .unwrap_or((MouseProtocolMode::None, MouseProtocolEncoding::Default));
        let shift = ui.input(|input| input.modifiers.shift);
        let pointer = ui.input(|input| input.pointer.clone());
        let position = pointer.interact_pos().unwrap_or(rect.center());
        let (row, col) = cell_at(position, origin, cell_width, row_height, rows, cols);

        if mode != MouseProtocolMode::None && !shift {
            let mut bytes = Vec::new();
            let press = matches!(
                mode,
                MouseProtocolMode::Press
                    | MouseProtocolMode::PressRelease
                    | MouseProtocolMode::ButtonMotion
                    | MouseProtocolMode::AnyMotion
            );
            let release = matches!(
                mode,
                MouseProtocolMode::PressRelease
                    | MouseProtocolMode::ButtonMotion
                    | MouseProtocolMode::AnyMotion
            );

            if press && response.hovered() && pointer.primary_pressed() {
                bytes.extend(mouse_sequence(encoding, 0, col, row, false));
            }
            if release && pointer.primary_released() {
                bytes.extend(mouse_sequence(encoding, 0, col, row, true));
            }
            if press && response.hovered() && pointer.button_pressed(PointerButton::Middle) {
                bytes.extend(mouse_sequence(encoding, 1, col, row, false));
            }
            if release && pointer.button_released(PointerButton::Middle) {
                bytes.extend(mouse_sequence(encoding, 1, col, row, true));
            }
            if press && response.hovered() && pointer.button_pressed(PointerButton::Secondary) {
                bytes.extend(mouse_sequence(encoding, 2, col, row, false));
            }
            if release && pointer.button_released(PointerButton::Secondary) {
                bytes.extend(mouse_sequence(encoding, 2, col, row, true));
            }

            if matches!(
                mode,
                MouseProtocolMode::ButtonMotion | MouseProtocolMode::AnyMotion
            ) {
                let moved = self.last_mouse_cell != Some((row, col));
                if moved && (pointer.primary_down() || mode == MouseProtocolMode::AnyMotion) {
                    let button = if pointer.primary_down() { 32 } else { 35 };
                    bytes.extend(mouse_sequence(encoding, button, col, row, false));
                    self.last_mouse_cell = Some((row, col));
                }
            }

            if response.hovered() {
                let delta = ui.input(|input| input.raw_scroll_delta.y);
                if delta.abs() > 0.5 {
                    let button = if delta > 0.0 { 64 } else { 65 };
                    let steps = (delta.abs() / 40.0).round().clamp(1.0, 3.0) as usize;
                    for _ in 0..steps {
                        bytes.extend(mouse_sequence(encoding, button, col, row, false));
                    }
                }
            }

            if !bytes.is_empty() {
                if let Some(session) = self.sessions.get_mut(&pane) {
                    session.write_bytes(&bytes);
                }
            }
            return;
        }

        if pointer.primary_pressed() && response.hovered() {
            if let Some(session) = self.sessions.get_mut(&pane) {
                session.start_selection(row, col);
            }
            response.request_focus();
        }
        if pointer.primary_down() {
            if let Some(session) = self.sessions.get_mut(&pane) {
                session.update_selection(row, col);
            }
        }
        if pointer.primary_released() {
            if let Some(session) = self.sessions.get_mut(&pane) {
                session.finish_selection();
            }
        }

        if response.hovered() {
            let delta = ui.input(|input| input.raw_scroll_delta.y);
            if delta.abs() > 0.5 {
                let lines = (delta / row_height).round() as i32;
                if let Some(session) = self.sessions.get_mut(&pane) {
                    session.scroll_by(lines);
                }
            }
        }
    }

    fn empty_state(&mut self, ui: &mut Ui, rect: Rect) {
        let theme = self.theme;
        let painter = ui.painter();
        let center = rect.center();
        theme::paint_fern(
            painter,
            Rect::from_center_size(center + Vec2::new(0.0, -56.0), Vec2::splat(56.0)),
            theme.accent,
            2.0,
        );
        painter.text(
            center + Vec2::new(0.0, 6.0),
            Align2::CENTER_CENTER,
            "No terminal open",
            FontId::proportional(18.0),
            theme.text,
        );
        painter.text(
            center + Vec2::new(0.0, 28.0),
            Align2::CENTER_CENTER,
            "Ctrl+Shift+T opens a new tab",
            FontId::proportional(11.5),
            theme.muted,
        );

        let button = Rect::from_center_size(center + Vec2::new(0.0, 70.0), Vec2::new(142.0, 32.0));
        let response = ui.interact(button, Id::new("terminal-f-empty-new"), Sense::click());
        painter.rect_filled(
            button,
            Rounding::same(6.0),
            if response.hovered() {
                theme.accent_soft
            } else {
                theme.panel_hi
            },
        );
        painter.rect_stroke(
            button,
            Rounding::same(6.0),
            Stroke::new(1.0_f32, theme.border),
        );
        painter.text(
            button.center(),
            Align2::CENTER_CENTER,
            "New terminal",
            FontId::proportional(12.5),
            theme.text,
        );
        if response.clicked() {
            self.new_tab();
        }
    }

    fn command_palette(&mut self, ctx: &egui::Context) {
        let (mut down, mut up, mut enter, mut escape) = (false, false, false, false);
        ctx.input_mut(|input| {
            down = input.consume_key(Modifiers::NONE, Key::ArrowDown);
            up = input.consume_key(Modifiers::NONE, Key::ArrowUp);
            enter = input.consume_key(Modifiers::NONE, Key::Enter);
            escape = input.consume_key(Modifiers::NONE, Key::Escape);
        });
        if escape {
            self.show_palette = false;
            return;
        }

        let theme = self.theme;
        let mut chosen = None;
        let mut close = false;

        egui::Area::new(Id::new("terminal-f-palette"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 54.0))
            .show(ctx, |ui| {
                Frame::none()
                    .fill(theme.panel)
                    .stroke(Stroke::new(1.0_f32, theme.border))
                    .rounding(Rounding::same(10.0))
                    .inner_margin(Margin::same(12.0))
                    .show(ui, |ui| {
                        ui.set_width(470.0);
                        ui.label(
                            RichText::new("COMMAND PALETTE")
                                .size(9.5)
                                .color(theme.muted),
                        );
                        ui.add_space(4.0);
                        let response = ui.add(
                            TextEdit::singleline(&mut self.palette_query)
                                .hint_text("Type a command…")
                                .desired_width(f32::INFINITY),
                        );
                        if self.palette_focus {
                            response.request_focus();
                            self.palette_focus = false;
                        }
                        if response.changed() {
                            self.palette_sel = 0;
                        }
                        ui.add_space(6.0);

                        let query = self.palette_query.trim().to_lowercase();
                        let matches: Vec<usize> = ACTIONS
                            .iter()
                            .enumerate()
                            .filter(|(_, action)| {
                                query.is_empty()
                                    || action.label.to_lowercase().contains(&query)
                                    || action.keywords.contains(&query)
                            })
                            .map(|(index, _)| index)
                            .collect();

                        if matches.is_empty() {
                            ui.label(
                                RichText::new("No matching command")
                                    .small()
                                    .color(theme.muted),
                            );
                        } else {
                            if self.palette_sel >= matches.len() {
                                self.palette_sel = matches.len() - 1;
                            }
                            if down {
                                self.palette_sel = (self.palette_sel + 1) % matches.len();
                            }
                            if up {
                                self.palette_sel =
                                    (self.palette_sel + matches.len() - 1) % matches.len();
                            }
                            if enter {
                                chosen = Some(ACTIONS[matches[self.palette_sel]].id);
                            }

                            egui::ScrollArea::vertical()
                                .max_height(310.0)
                                .show(ui, |ui| {
                                    for (row, action_index) in matches.iter().enumerate() {
                                        let action = &ACTIONS[*action_index];
                                        let selected = row == self.palette_sel;
                                        let row_fill = if selected {
                                            theme.panel_hi
                                        } else {
                                            Color32::TRANSPARENT
                                        };
                                        let inner = Frame::none()
                                            .fill(row_fill)
                                            .rounding(Rounding::same(6.0))
                                            .inner_margin(Margin::symmetric(8.0, 5.0))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.set_min_width(ui.available_width());
                                                    ui.label(
                                                        RichText::new(action.label)
                                                            .color(theme.text),
                                                    );
                                                    ui.with_layout(
                                                        Layout::right_to_left(Align::Center),
                                                        |ui| {
                                                            ui.label(
                                                                RichText::new(action.hint)
                                                                    .small()
                                                                    .color(theme.muted),
                                                            );
                                                        },
                                                    );
                                                });
                                            });
                                        let response = inner.response.interact(Sense::click());
                                        if response.hovered() {
                                            self.palette_sel = row;
                                        }
                                        if response.clicked() {
                                            chosen = Some(action.id);
                                        }
                                    }
                                });
                        }

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("↑↓ navigate   Enter run   Esc close")
                                    .small()
                                    .color(theme.faint),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button(RichText::new("Close").small()).clicked() {
                                    close = true;
                                }
                            });
                        });
                    });
            });

        if close {
            self.show_palette = false;
        }
        if let Some(action) = chosen {
            self.show_palette = false;
            self.execute_action(ctx, action);
        }
    }

    fn execute_action(&mut self, ctx: &egui::Context, action: ActionId) {
        match action {
            ActionId::NewTab => self.new_tab(),
            ActionId::ClosePane => self.close_active_pane(),
            ActionId::SplitRight => self.split_active(SplitDir::Right),
            ActionId::SplitDown => self.split_active(SplitDir::Down),
            ActionId::NextTab => self.next_tab(1),
            ActionId::PrevTab => self.next_tab(-1),
            ActionId::NextPane => self.next_pane(1),
            ActionId::PrevPane => self.next_pane(-1),
            ActionId::Copy => self.copy_selection(),
            ActionId::Paste => ctx.send_viewport_cmd(ViewportCommand::RequestPaste),
            ActionId::Restart => self.restart_active(),
            ActionId::Theme => {
                let next = self.theme.name.next();
                self.config.theme = next.key().to_owned();
                self.apply_config();
                self.config.save();
                self.toast(format!("Theme: {}", next.label()));
            }
            ActionId::Settings => self.show_settings = true,
            ActionId::About => self.toast(format!(
                "TerminalF {} · LinuxFern · MIT",
                env!("CARGO_PKG_VERSION")
            )),
        }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_settings;
        if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            open = false;
        }
        let mut config = self.config.clone();
        let mut close = false;
        let theme = self.theme;

        egui::Window::new("Settings · TerminalF")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.add_space(2.0);

                ui.horizontal(|ui| {
                    ui.label("Theme");
                    let mut selected = ThemeName::parse(&config.theme);
                    egui::ComboBox::from_id_salt("terminal-f-theme")
                        .selected_text(selected.label())
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            for name in ThemeName::ALL {
                                if ui
                                    .selectable_label(selected == name, name.label())
                                    .clicked()
                                {
                                    selected = name;
                                }
                            }
                        });
                    if selected != ThemeName::parse(&config.theme) {
                        config.theme = selected.key().to_owned();
                    }
                });

                ui.add(
                    egui::Slider::new(&mut config.font_size, 9.0..=28.0).text("Terminal font size"),
                );
                ui.add(egui::Slider::new(&mut config.padding, 0.0..=24.0).text("Padding"));
                ui.horizontal(|ui| {
                    ui.label("Scrollback");
                    ui.add(
                        egui::DragValue::new(&mut config.scrollback)
                            .range(100..=200_000)
                            .speed(100.0),
                    );
                    ui.label("lines");
                });

                ui.horizontal(|ui| {
                    ui.label("Cursor");
                    egui::ComboBox::from_id_salt("terminal-f-cursor")
                        .selected_text(match config.cursor_style.as_str() {
                            "bar" => "Bar",
                            "underline" => "Underline",
                            _ => "Block",
                        })
                        .width(120.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut config.cursor_style,
                                "block".to_owned(),
                                "Block",
                            );
                            ui.selectable_value(&mut config.cursor_style, "bar".to_owned(), "Bar");
                            ui.selectable_value(
                                &mut config.cursor_style,
                                "underline".to_owned(),
                                "Underline",
                            );
                        });
                    ui.checkbox(&mut config.cursor_blink, "Blink");
                });

                ui.horizontal(|ui| {
                    ui.label("Shell");
                    let mut shell = config.shell.clone().unwrap_or_default();
                    let response = ui.add(
                        TextEdit::singleline(&mut shell)
                            .hint_text("$SHELL")
                            .desired_width(f32::INFINITY),
                    );
                    if response.changed() {
                        config.shell = if shell.trim().is_empty() {
                            None
                        } else {
                            Some(shell)
                        };
                    }
                });

                ui.add_space(4.0);
                ui.label(
                    RichText::new("Config is saved to ~/.config/terminal-f/config.json")
                        .small()
                        .color(theme.muted),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Restore defaults").clicked() {
                        config = Config::default();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            close = true;
                        }
                    });
                });
            });

        if config != self.config {
            self.config = config;
            self.apply_config();
        }
        if close || !open {
            self.config.save();
            self.show_settings = false;
        }
    }

    fn show_toast(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|input| input.time);
        let expired = self
            .toast
            .as_ref()
            .map(|toast| now > toast.until)
            .unwrap_or(false);
        if expired {
            self.toast = None;
            return;
        }
        let Some(text) = self.toast.as_ref().map(|toast| toast.text.clone()) else {
            return;
        };
        let theme = self.theme;
        egui::Area::new(Id::new("terminal-f-toast"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-18.0, -18.0))
            .interactable(false)
            .show(ctx, |ui| {
                Frame::none()
                    .fill(theme.panel_hi)
                    .stroke(Stroke::new(1.0_f32, theme.border))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(Margin::symmetric(12.0, 8.0))
                    .show(ui, |ui| {
                        ui.label(RichText::new(text).color(theme.text));
                    });
            });
    }
}

impl eframe::App for TerminalApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_sessions();
        self.handle_shortcuts(ctx);
        self.handle_terminal_input(ctx);

        self.title_bar(ctx);
        self.render_central(ctx);

        if self.show_palette {
            self.command_palette(ctx);
        }
        if self.show_settings {
            self.settings_window(ctx);
        }
        self.show_toast(ctx);

        if ctx.input(|input| input.focused) && self.config.cursor_blink {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }
}

fn cell_colors(cell: &vt100::Cell, theme: &Theme) -> (Color32, Color32) {
    let mut fg = ui_color(cell.fgcolor(), theme, false);
    let mut bg = ui_color(cell.bgcolor(), theme, true);
    if cell.inverse() {
        std::mem::swap(&mut fg, &mut bg);
    }
    (fg, bg)
}

fn ui_color(color: Color, theme: &Theme, is_background: bool) -> Color32 {
    match color {
        Color::Default => {
            if is_background {
                theme.bg
            } else {
                theme.text
            }
        }
        Color::Idx(index) => {
            if (index as usize) < theme.ansi.len() {
                theme.ansi[index as usize]
            } else {
                theme::xterm_color(index)
            }
        }
        Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

fn is_selected(bounds: Option<((u16, u16), (u16, u16))>, row: u16, col: u16) -> bool {
    let Some(((row1, col1), (row2, col2))) = bounds else {
        return false;
    };
    if row < row1 || row > row2 {
        return false;
    }
    if row1 == row2 {
        return col >= col1 && col <= col2;
    }
    if row == row1 {
        return col >= col1;
    }
    if row == row2 {
        return col <= col2;
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn paint_bg(
    painter: &egui::Painter,
    origin_x: f32,
    y: f32,
    start: u16,
    end: u16,
    cell_width: f32,
    row_height: f32,
    color: Color32,
) {
    if end <= start {
        return;
    }
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(origin_x + start as f32 * cell_width, y),
            Vec2::new((end - start) as f32 * cell_width, row_height),
        ),
        0.0,
        color,
    );
}

fn draw_run(
    painter: &egui::Painter,
    x: f32,
    y: f32,
    text: &str,
    font: &FontId,
    color: Color32,
    bold: bool,
) {
    let position = Pos2::new(x, y);
    painter.text(position, Align2::LEFT_CENTER, text, font.clone(), color);
    if bold {
        painter.text(
            position + Vec2::new(0.45, 0.0),
            Align2::LEFT_CENTER,
            text,
            font.clone(),
            color,
        );
    }
}

fn cursor_visible(ui: &Ui, blink: bool) -> bool {
    if !blink {
        return true;
    }
    let time = ui.input(|input| input.time);
    ((time * 1.6) as i64) % 2 == 0
}

fn cell_at(
    position: Pos2,
    origin: Pos2,
    cell_width: f32,
    row_height: f32,
    rows: u16,
    cols: u16,
) -> (u16, u16) {
    let col = ((position.x - origin.x) / cell_width.max(1.0))
        .floor()
        .clamp(0.0, cols.saturating_sub(1) as f32) as u16;
    let row = ((position.y - origin.y) / row_height.max(1.0))
        .floor()
        .clamp(0.0, rows.saturating_sub(1) as f32) as u16;
    (row, col)
}

fn encode_key(key: Key, modifiers: Modifiers, application_cursor: bool) -> Option<Vec<u8>> {
    let ctrl = modifiers.ctrl || modifiers.command;
    let alt = modifiers.alt;
    let shift = modifiers.shift;

    if ctrl && !alt {
        if let Some(byte) = control_byte(key) {
            return Some(vec![byte]);
        }
    }

    let special = matches!(
        key,
        Key::Enter
            | Key::Tab
            | Key::Escape
            | Key::Backspace
            | Key::ArrowUp
            | Key::ArrowDown
            | Key::ArrowLeft
            | Key::ArrowRight
            | Key::Home
            | Key::End
            | Key::Insert
            | Key::Delete
            | Key::PageUp
            | Key::PageDown
            | Key::F1
            | Key::F2
            | Key::F3
            | Key::F4
            | Key::F5
            | Key::F6
            | Key::F7
            | Key::F8
            | Key::F9
            | Key::F10
            | Key::F11
            | Key::F12
    );
    if alt && !ctrl && !special {
        return Some(vec![0x1b]);
    }

    let sequence = match key {
        Key::Enter => Some(b"\r".to_vec()),
        Key::Tab if shift => Some(b"\x1b[Z".to_vec()),
        Key::Tab => Some(b"\t".to_vec()),
        Key::Backspace => Some(if ctrl { vec![0x08] } else { vec![0x7f] }),
        Key::Escape => Some(vec![0x1b]),
        Key::ArrowUp => Some(csi_arrow(b'A', modifiers, application_cursor)),
        Key::ArrowDown => Some(csi_arrow(b'B', modifiers, application_cursor)),
        Key::ArrowRight => Some(csi_arrow(b'C', modifiers, application_cursor)),
        Key::ArrowLeft => Some(csi_arrow(b'D', modifiers, application_cursor)),
        Key::Home => Some(csi_end(b'H', modifiers, application_cursor)),
        Key::End => Some(csi_end(b'F', modifiers, application_cursor)),
        Key::Insert => Some(csi_tilde(2, modifiers)),
        Key::Delete => Some(csi_tilde(3, modifiers)),
        Key::PageUp => Some(csi_tilde(5, modifiers)),
        Key::PageDown => Some(csi_tilde(6, modifiers)),
        Key::F1 => Some(csi_ss3(b'P', modifiers)),
        Key::F2 => Some(csi_ss3(b'Q', modifiers)),
        Key::F3 => Some(csi_ss3(b'R', modifiers)),
        Key::F4 => Some(csi_ss3(b'S', modifiers)),
        Key::F5 => Some(csi_tilde(15, modifiers)),
        Key::F6 => Some(csi_tilde(17, modifiers)),
        Key::F7 => Some(csi_tilde(18, modifiers)),
        Key::F8 => Some(csi_tilde(19, modifiers)),
        Key::F9 => Some(csi_tilde(20, modifiers)),
        Key::F10 => Some(csi_tilde(21, modifiers)),
        Key::F11 => Some(csi_tilde(23, modifiers)),
        Key::F12 => Some(csi_tilde(24, modifiers)),
        _ => None,
    };

    if alt && !ctrl {
        sequence.map(|mut bytes| {
            bytes.insert(0, 0x1b);
            bytes
        })
    } else {
        sequence
    }
}

fn control_byte(key: Key) -> Option<u8> {
    Some(match key {
        Key::A => 0x01,
        Key::B => 0x02,
        Key::C => 0x03,
        Key::D => 0x04,
        Key::E => 0x05,
        Key::F => 0x06,
        Key::G => 0x07,
        Key::H => 0x08,
        Key::I => 0x09,
        Key::J => 0x0a,
        Key::K => 0x0b,
        Key::L => 0x0c,
        Key::M => 0x0d,
        Key::N => 0x0e,
        Key::O => 0x0f,
        Key::P => 0x10,
        Key::Q => 0x11,
        Key::R => 0x12,
        Key::S => 0x13,
        Key::T => 0x14,
        Key::U => 0x15,
        Key::V => 0x16,
        Key::W => 0x17,
        Key::X => 0x18,
        Key::Y => 0x19,
        Key::Z => 0x1a,
        Key::Space | Key::Num2 => 0x00,
        Key::OpenBracket => 0x1b,
        Key::Backslash => 0x1c,
        Key::CloseBracket => 0x1d,
        Key::Num6 => 0x1e,
        Key::Minus | Key::Slash => 0x1f,
        _ => return None,
    })
}

fn modifier_code(modifiers: Modifiers) -> u8 {
    1 + u8::from(modifiers.shift)
        + u8::from(modifiers.alt) * 2
        + u8::from(modifiers.ctrl || modifiers.command) * 4
}

fn csi_arrow(key: u8, modifiers: Modifiers, application_cursor: bool) -> Vec<u8> {
    let code = modifier_code(modifiers);
    if code > 1 {
        format!("\x1b[1;{code}{}", key as char).into_bytes()
    } else if application_cursor {
        format!("\x1bO{}", key as char).into_bytes()
    } else {
        format!("\x1b[{}", key as char).into_bytes()
    }
}

fn csi_end(key: u8, modifiers: Modifiers, application_cursor: bool) -> Vec<u8> {
    let code = modifier_code(modifiers);
    if code > 1 {
        format!("\x1b[1;{code}{}", key as char).into_bytes()
    } else if application_cursor {
        format!("\x1bO{}", key as char).into_bytes()
    } else {
        format!("\x1b[{}", key as char).into_bytes()
    }
}

fn csi_tilde(number: u8, modifiers: Modifiers) -> Vec<u8> {
    let code = modifier_code(modifiers);
    if code > 1 {
        format!("\x1b[{number};{code}~").into_bytes()
    } else {
        format!("\x1b[{number}~").into_bytes()
    }
}

fn csi_ss3(key: u8, modifiers: Modifiers) -> Vec<u8> {
    let code = modifier_code(modifiers);
    if code > 1 {
        format!("\x1b[1;{code}{}", key as char).into_bytes()
    } else {
        format!("\x1bO{}", key as char).into_bytes()
    }
}

fn split_rects(rect: Rect, dir: SplitDir, ratio: f32) -> (Rect, Rect, Rect) {
    let ratio = ratio.clamp(0.15, 0.85);
    match dir {
        SplitDir::Right => {
            let available = (rect.width() - 1.0).max(1.0);
            let first_width = (available * ratio).round();
            let first = Rect::from_min_size(rect.min, Vec2::new(first_width, rect.height()));
            let divider = Rect::from_min_size(
                Pos2::new(rect.left() + first_width, rect.top()),
                Vec2::new(1.0, rect.height()),
            );
            let second = Rect::from_min_size(
                Pos2::new(divider.right(), rect.top()),
                Vec2::new((rect.right() - divider.right()).max(1.0), rect.height()),
            );
            (first, second, divider)
        }
        SplitDir::Down => {
            let available = (rect.height() - 1.0).max(1.0);
            let first_height = (available * ratio).round();
            let first = Rect::from_min_size(rect.min, Vec2::new(rect.width(), first_height));
            let divider = Rect::from_min_size(
                Pos2::new(rect.left(), rect.top() + first_height),
                Vec2::new(rect.width(), 1.0),
            );
            let second = Rect::from_min_size(
                Pos2::new(rect.left(), divider.bottom()),
                Vec2::new(rect.width(), (rect.bottom() - divider.bottom()).max(1.0)),
            );
            (first, second, divider)
        }
    }
}

fn truncate_text(painter: &egui::Painter, text: &str, font: &FontId, max_width: f32) -> String {
    if painter
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x
        <= max_width
    {
        return text.to_owned();
    }
    let mut out = String::new();
    for character in text.chars() {
        let mut candidate = out.clone();
        candidate.push(character);
        candidate.push('…');
        if painter
            .layout_no_wrap(candidate, font.clone(), Color32::WHITE)
            .size()
            .x
            > max_width
        {
            break;
        }
        out.push(character);
    }
    out.push('…');
    out
}

fn paint_plus(painter: &egui::Painter, rect: Rect, color: Color32) {
    let center = rect.center();
    let half = 5.0;
    let stroke = Stroke::new(1.4_f32, color);
    painter.line_segment(
        [
            Pos2::new(center.x - half, center.y),
            Pos2::new(center.x + half, center.y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x, center.y - half),
            Pos2::new(center.x, center.y + half),
        ],
        stroke,
    );
}

fn paint_window_control(
    painter: &egui::Painter,
    rect: Rect,
    control: WinControl,
    color: Color32,
    maximized: bool,
) {
    let center = rect.center();
    let stroke = Stroke::new(1.2_f32, color);
    match control {
        WinControl::Minimize => {
            painter.line_segment(
                [
                    Pos2::new(center.x - 5.0, center.y),
                    Pos2::new(center.x + 5.0, center.y),
                ],
                stroke,
            );
        }
        WinControl::Maximize => {
            if maximized {
                let back =
                    Rect::from_center_size(center + Vec2::new(1.5, -1.5), Vec2::new(8.0, 8.0));
                let front =
                    Rect::from_center_size(center + Vec2::new(-1.5, 1.5), Vec2::new(8.0, 8.0));
                painter.rect_stroke(back, Rounding::same(1.0), stroke);
                painter.rect_filled(front, Rounding::same(1.0), color);
            } else {
                let box_rect = Rect::from_center_size(center, Vec2::new(10.0, 10.0));
                painter.rect_stroke(box_rect, Rounding::same(1.5), stroke);
            }
        }
        WinControl::Close => {
            let half = 4.6;
            painter.line_segment(
                [
                    Pos2::new(center.x - half, center.y - half),
                    Pos2::new(center.x + half, center.y + half),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + half, center.y - half),
                    Pos2::new(center.x - half, center.y + half),
                ],
                stroke,
            );
        }
    }
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let home = dirs::home_dir();

    let mut mono_candidates: Vec<PathBuf> = vec![
        PathBuf::from("/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/firacode/FiraCode-Regular.ttf"),
        PathBuf::from("/usr/share/fonts/opentype/firacode/FiraCode-Regular.otf"),
        PathBuf::from("/usr/share/fonts/truetype/cascadia-code/CascadiaCode.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/cascadia-mono/CascadiaMono.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"),
        PathBuf::from("/usr/share/fonts/TTF/DejaVuSansMono.ttf"),
        PathBuf::from("C:\\Windows\\Fonts\\CascadiaMono.ttf"),
        PathBuf::from("C:\\Windows\\Fonts\\consola.ttf"),
    ];
    if let Some(home) = &home {
        mono_candidates.push(home.join(".local/share/fonts/JetBrainsMono-Regular.ttf"));
        mono_candidates.push(home.join(".local/share/fonts/FiraCode-Regular.ttf"));
    }
    if let Some(path) = mono_candidates.iter().find(|path| path.is_file()) {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                "terminal-f-mono".to_owned(),
                egui::FontData::from_owned(bytes),
            );
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "terminal-f-mono".to_owned());
        }
    }

    let mut ui_candidates: Vec<PathBuf> = vec![
        PathBuf::from("/usr/share/fonts/truetype/cantarell/Cantarell-Regular.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
        PathBuf::from("/usr/share/fonts/TTF/DejaVuSans.ttf"),
        PathBuf::from("C:\\Windows\\Fonts\\segoeui.ttf"),
        PathBuf::from("C:\\Windows\\Fonts\\SegoeUI.ttf"),
    ];
    if let Some(home) = &home {
        ui_candidates.push(home.join(".local/share/fonts/Cantarell-Regular.ttf"));
    }
    if let Some(path) = ui_candidates.iter().find(|path| path.is_file()) {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                "terminal-f-ui".to_owned(),
                egui::FontData::from_owned(bytes),
            );
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "terminal-f-ui".to_owned());
        }
    }

    ctx.set_fonts(fonts);
}

pub fn app_icon() -> egui::IconData {
    const SIZE: u32 = 64;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            if inside_rounded(px, py, 2.0, 2.0, 60.0, 60.0, 14.0) {
                let index = ((y * SIZE + x) * 4) as usize;
                rgba[index] = 12;
                rgba[index + 1] = 18;
                rgba[index + 2] = 16;
                rgba[index + 3] = 255;
            }
        }
    }

    let accent = [127u8, 224, 160, 255];
    draw_icon_line(&mut rgba, 32.0, 56.0, 32.0, 8.0, 2.0, accent);
    for (index, (y, len)) in [(44.0, 13.0), (36.0, 11.0), (28.0, 9.0), (20.0, 7.0)]
        .iter()
        .enumerate()
    {
        let offset = index as f32 * 0.7;
        draw_icon_line(
            &mut rgba,
            32.0,
            *y,
            32.0 - len,
            *y - len * 0.55 + offset,
            1.8,
            accent,
        );
        draw_icon_line(
            &mut rgba,
            32.0,
            *y,
            32.0 + len,
            *y - len * 0.55 + offset,
            1.8,
            accent,
        );
    }

    egui::IconData {
        rgba,
        width: SIZE,
        height: SIZE,
    }
}

fn inside_rounded(px: f32, py: f32, x: f32, y: f32, width: f32, height: f32, radius: f32) -> bool {
    let cx = px.clamp(x + radius, x + width - radius);
    let cy = py.clamp(y + radius, y + height - radius);
    let dx = px - cx;
    let dy = py - cy;
    dx * dx + dy * dy <= radius * radius
}

fn draw_icon_line(rgba: &mut [u8], x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: [u8; 4]) {
    let min_x = x0.min(x1) - width;
    let max_x = x0.max(x1) + width;
    let min_y = y0.min(y1) - width;
    let max_y = y0.max(y1) + width;
    for y in min_y.floor().max(0.0) as i32..=max_y.ceil().min(63.0) as i32 {
        for x in min_x.floor().max(0.0) as i32..=max_x.ceil().min(63.0) as i32 {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            if distance_to_segment(px, py, x0, y0, x1, y1) <= width {
                let index = ((y as u32 * SIZE_DIM + x as u32) * 4) as usize;
                rgba[index..index + 4].copy_from_slice(&color);
            }
        }
    }
}

const SIZE_DIM: u32 = 64;

fn distance_to_segment(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let length_squared = dx * dx + dy * dy;
    if length_squared <= f32::EPSILON {
        return ((px - x0).powi(2) + (py - y0).powi(2)).sqrt();
    }
    let t = (((px - x0) * dx + (py - y0) * dy) / length_squared).clamp(0.0, 1.0);
    let x = x0 + t * dx;
    let y = y0 + t * dy;
    ((px - x).powi(2) + (py - y).powi(2)).sqrt()
}
