#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod i18n;
mod island_app;
mod island_theme;
mod math;
mod mee6_api;
mod mee6_http;
mod ocr;
mod progress;
mod renderer;
mod sound;
mod spring;
mod startup;
mod theme;
mod update_check;
mod window;

use egui::IconData;
use island_app::{CANVAS_H, CANVAS_W};

fn load_app_icon() -> Option<IconData> {
    let bytes = include_bytes!("../assets/logo.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some(IconData {
        rgba: img.into_raw(),
        width: w,
        height: h,
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("MEE6 Dynamic Insland by hansuke")
        .with_inner_size([CANVAS_W, CANVAS_H])
        .with_decorations(false)
        .with_transparent(false)
        .with_always_on_top()
        .with_taskbar(false)
        .with_resizable(false)
        .with_drag_and_drop(true);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    window::run(viewport)
}
