#![windows_subsystem = "windows"]

mod app;
mod audit;
mod editor;
mod models;
mod pdf_engine;
mod pipeline;
mod printing;
mod security;
mod selection;
mod stirling_tools;
mod stirling_ui;
mod toolkit;

use app::RustPdfApp;
use eframe::egui::Vec2;
use std::env;
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let icon_data = if let Ok(img) = image::load_from_memory(include_bytes!("../assets/app_icon.png")) {
        let rgba = img.into_rgba8();
        let (width, height) = rgba.dimensions();
        Some(eframe::egui::IconData {
            rgba: rgba.into_raw(),
            width,
            height,
        })
    } else {
        None
    };

    let mut viewport_builder = eframe::egui::ViewportBuilder::default()
        .with_inner_size(Vec2::new(1100.0, 750.0))
        .with_min_inner_size(Vec2::new(600.0, 450.0))
        .with_title("RustPDF Pro - Stirling-Class Native PDF Suite")
        .with_drag_and_drop(true);

    if let Some(icon) = icon_data {
        viewport_builder = viewport_builder.with_icon(icon);
    }

    let native_options = eframe::NativeOptions {
        viewport: viewport_builder,
        ..Default::default()
    };

    // Check if user launched application with a PDF file argument
    let args: Vec<String> = env::args().collect();
    let initial_file = if args.len() > 1 {
        let candidate = PathBuf::from(&args[1]);
        if candidate.exists()
            && candidate
                .extension()
                .and_then(|s| s.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("pdf"))
                == Some(true)
        {
            Some(candidate)
        } else {
            None
        }
    } else {
        None
    };

    eframe::run_native(
        "RustPDF",
        native_options,
        Box::new(move |cc| {
            let mut app = RustPdfApp::new(cc);
            if let Some(path) = initial_file {
                app.open_file(path);
            }
            Box::new(app)
        }),
    )
}
