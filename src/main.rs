// Copyright 2026 Abhijeet Yadav (mrdarksidetm)

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod cbr;
mod cbz;
mod covers;
mod db;
mod diag;
mod epub;
mod fb2;
mod mobi_reader;
mod pdf;
mod text_extract;
mod updater;

use std::path::PathBuf;

use app::BookwormApp;
use diag::Diagnostics;
use eframe::egui;

fn main() -> eframe::Result<()> {
    Diagnostics::install_panic_hook();
    let mut diag = Diagnostics::start();

    let initial_file: Option<PathBuf> = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| p.is_file());

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Bookworm")
        .with_inner_size([1060.0, 700.0])
        .with_min_inner_size([640.0, 420.0])
        .with_visible(true)
        .with_active(true);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        // Use OpenGL (glow) instead of wgpu/Vulkan for reliable, low-RAM
        // rendering on older GPUs such as Intel Haswell HD Graphics 4400.
        renderer: eframe::Renderer::Glow,
        vsync: true,
        multisampling: 0,
        ..Default::default()
    };

    diag.mark("before_eframe_run");

    eframe::run_native(
        "Bookworm",
        options,
        Box::new(move |cc| {
            diag.mark("eframe_context_ready");
            if let Some(gl) = &cc.gl {
                use eframe::glow::HasContext as _;
                let renderer = unsafe { gl.get_parameter_string(eframe::glow::RENDERER) };
                diag.set_gl_renderer(renderer);
            }
            Ok(Box::new(BookwormApp::new(cc, initial_file, diag)))
        }),
    )
}

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/bookworm-64.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}
