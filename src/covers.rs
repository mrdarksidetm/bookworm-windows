// Compact cover thumbnail storage (<= 200px wide PNG in %APPDATA%\Bookworm\covers).
// Extracted once on book import to keep Library RAM & disk usage tiny.

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

use eframe::egui;
use image::imageops::FilterType;
use image::{DynamicImage, ImageReader};

const MAX_THUMB_WIDTH: u32 = 200;

pub fn covers_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA")
        .map(|d| PathBuf::from(d).join("Bookworm"))
        .unwrap_or_else(|| PathBuf::from("."));
    #[cfg(not(target_os = "windows"))]
    let base = std::env::var_os("HOME")
        .map(|d| PathBuf::from(d).join(".local/share/bookworm"))
        .unwrap_or_else(|| PathBuf::from("."));

    let dir = base.join("covers");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn cover_path(book_id: i64) -> PathBuf {
    covers_dir().join(format!("{book_id}.png"))
}

pub fn save_cover_from_bytes(book_id: i64, bytes: &[u8]) -> bool {
    let Ok(reader) = ImageReader::new(Cursor::new(bytes)).with_guessed_format() else {
        return false;
    };
    let Ok(img) = reader.decode() else {
        return false;
    };
    save_cover_image(book_id, &img)
}

pub fn save_cover_image(book_id: i64, img: &DynamicImage) -> bool {
    let resized = if img.width() > MAX_THUMB_WIDTH {
        let ratio = MAX_THUMB_WIDTH as f32 / img.width() as f32;
        let new_h = (img.height() as f32 * ratio).round().max(1.0) as u32;
        img.resize_exact(MAX_THUMB_WIDTH, new_h, FilterType::Triangle)
    } else {
        img.clone()
    };
    resized.save(cover_path(book_id)).is_ok()
}

pub fn load_cover_color_image(book_id: i64) -> Option<egui::ColorImage> {
    let path = cover_path(book_id);
    if !path.is_file() {
        return None;
    }
    let img = ImageReader::open(path).ok()?.decode().ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}

pub fn remove_cover(book_id: i64) {
    let path = cover_path(book_id);
    if path.is_file() {
        let _ = fs::remove_file(path);
    }
}
