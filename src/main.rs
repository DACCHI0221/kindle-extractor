#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod config;
mod images;
mod kindle;
mod models;
mod ui;
mod updater;

use models::{APP_TITLE, APP_VERSION};
use std::sync::Arc;
use ui::app::KindleExtractorApp;

pub fn build_app_icon() -> Arc<egui::IconData> {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];

    let set_px = |buf: &mut [u8], x: usize, y: usize, r: u8, g: u8, b: u8, a: u8| {
        if x < size && y < size {
            let idx = (y * size + x) * 4;
            buf[idx] = r;
            buf[idx + 1] = g;
            buf[idx + 2] = b;
            buf[idx + 3] = a;
        }
    };

    let r_outer = 7.0_f32;
    let half = (size as f32 - 1.0) * 0.5;
    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 - half).abs() - (half - r_outer);
            let dy = (y as f32 - half).abs() - (half - r_outer);
            let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r_outer;
            if dist <= 0.5 {
                let alpha = ((-dist + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
                if dist > -1.3 {
                    set_px(&mut rgba, x, y, 0x46, 0x41, 0x3A, alpha);
                } else {
                    set_px(&mut rgba, x, y, 0x1C, 0x1A, 0x18, alpha);
                }
            }
        }
    }

    for y in 9..=22 {
        set_px(&mut rgba, 8, y, 0xEF, 0xE9, 0xDE, 255);
        set_px(&mut rgba, 9, y, 0xEF, 0xE9, 0xDE, 255);
        set_px(&mut rgba, 15, y, 0xD4, 0x9B, 0x54, 255);
        set_px(&mut rgba, 16, y, 0xD4, 0x9B, 0x54, 255);
        set_px(&mut rgba, 22, y, 0xEF, 0xE9, 0xDE, 255);
        set_px(&mut rgba, 23, y, 0xEF, 0xE9, 0xDE, 255);
    }
    for x in 8..=15 {
        set_px(&mut rgba, x, 9, 0xEF, 0xE9, 0xDE, 255);
        set_px(&mut rgba, x, 10, 0xEF, 0xE9, 0xDE, 255);
        set_px(&mut rgba, x, 21, 0xEF, 0xE9, 0xDE, 255);
        set_px(&mut rgba, x, 22, 0xEF, 0xE9, 0xDE, 255);
    }
    for x in 16..=23 {
        set_px(&mut rgba, x, 9, 0xEF, 0xE9, 0xDE, 255);
        set_px(&mut rgba, x, 10, 0xEF, 0xE9, 0xDE, 255);
        set_px(&mut rgba, x, 21, 0xEF, 0xE9, 0xDE, 255);
        set_px(&mut rgba, x, 22, 0xEF, 0xE9, 0xDE, 255);
    }

    Arc::new(egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    })
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--self-check") {
        let cfg = config::load_config();
        let engines = kindle::detect::manage_supported_versions();
        println!(
            "Kindle Extractor v{APP_VERSION} self-check ok (models: {}, engines: {})",
            cfg.model_items.len(),
            engines.len()
        );
        return Ok(());
    }

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_TITLE)
            .with_inner_size([1180.0, 740.0])
            .with_min_inner_size([1180.0, 740.0])
            .with_resizable(false)
            .with_maximize_button(false)
            .with_decorations(false)
            .with_icon(build_app_icon())
            .with_drag_and_drop(cfg!(not(windows))),
        ..Default::default()
    };

    eframe::run_native(
        APP_TITLE,
        native_options,
        Box::new(|cc| Ok(Box::new(KindleExtractorApp::new(cc)))),
    )
}
