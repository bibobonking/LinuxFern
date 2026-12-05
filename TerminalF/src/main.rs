mod app;
mod config;
mod terminal;
mod theme;

use app::TerminalApp;
use config::Config;

fn main() -> eframe::Result<()> {
    let config = Config::load();

    let viewport = eframe::egui::ViewportBuilder::default()
        .with_title("TerminalF")
        .with_app_id("io.github.bibobonking.TerminalF")
        .with_inner_size([1040.0, 660.0])
        .with_min_inner_size([520.0, 320.0])
        .with_decorations(false)
        .with_transparent(false)
        .with_icon(app::app_icon());

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        vsync: true,
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        persist_window: false,
        ..Default::default()
    };

    eframe::run_native(
        "TerminalF",
        options,
        Box::new(move |cc| Ok(Box::new(TerminalApp::new(cc, config)))),
    )
}
