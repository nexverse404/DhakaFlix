#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]

mod app;
mod catalog;
mod covers;
mod diagnostics;
mod filename;
mod icons;
mod logging;
mod net;
mod player;
mod remote_search;
mod scanner;
mod servers;
mod settings;
mod theme;
mod ui;
mod widgets;

use eframe::egui;

/// Window icon decoded from the bundled brand mark.
fn window_icon() -> Option<egui::IconData> {
    let image = image::load_from_memory(include_bytes!("../assets/branding/dhakaflix-logo.png")).ok()?;
    let rgba = image.to_rgba8();
    Some(egui::IconData {
        rgba: rgba.to_vec(),
        width: rgba.width(),
        height: rgba.height(),
    })
}

fn main() -> eframe::Result {
    if std::env::args().skip(1).any(|arg| matches!(arg.as_str(), "--diagnostics" | "--diagnose" | "-d" | "diagnostics")) {
        diagnostics::attach_parent_console();
        std::process::exit(diagnostics::run());
    }
    let catalog = match app::load_catalog() {
        Ok(catalog) => catalog,
        Err(error) => {
            eprintln!("DhakaFlix: {error}");
            std::process::exit(1);
        }
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("DhakaFlix")
            .with_app_id("dhakaflix")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([1040.0, 680.0])
            .with_icon(window_icon().unwrap_or_else(|| egui::IconData {
                rgba: vec![0; 4],
                width: 1,
                height: 1,
            })),
        ..Default::default()
    };
    eframe::run_native(
        "DhakaFlix",
        options,
        Box::new(move |cc| Ok(Box::new(app::DhakaFlix::new(cc, catalog)))),
    )
}
