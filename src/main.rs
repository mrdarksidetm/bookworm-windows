// Copyright 2026 Abhijeet Yadav (mrdarksidetm)

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod cbz;
mod db;
mod epub;
mod fb2;
mod pdf;
mod text_extract;
mod updater;

use std::path::PathBuf;

use app::BookwormApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let initial_file: Option<PathBuf> = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| p.is_file());

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Bookworm")
            .with_inner_size([1060.0, 700.0])
            .with_min_inner_size([640.0, 420.0])
            .with_visible(true)
            .with_active(true)
            .with_minimized(false),
        // Use OpenGL (glow) instead of wgpu/Vulkan for reliable, low-RAM
        // rendering on older GPUs such as Intel Haswell HD Graphics 4400.
        renderer: eframe::Renderer::Glow,
        vsync: true,
        multisampling: 0,
        ..Default::default()
    };

    eframe::run_native(
        "Bookworm",
        options,
        Box::new(move |cc| Ok(Box::new(BookwormApp::new(cc, initial_file)))),
    )
}
