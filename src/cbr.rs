// CBR (RAR comic archive) reader using system 7z.exe or unrar.exe when installed.
// Extracts pages to a temporary directory that is deleted automatically on Drop.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use eframe::egui;
use image::ImageReader;

use crate::cbz::natural_cmp;

const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp"];

pub struct CbrBook {
    temp_dir: PathBuf,
    pages: Vec<PathBuf>,
}

impl CbrBook {
    pub fn open(path: &Path) -> Result<Self, String> {
        let tool = find_extractor().ok_or_else(|| {
            "CBR requires 7-Zip (7z.exe) or UnRAR (unrar.exe) installed on your PC. CBZ works built-in."
                .to_string()
        })?;

        let temp_dir = std::env::temp_dir().join(format!(
            "bookworm_cbr_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&temp_dir).map_err(|e| format!("Temp dir error: {e}"))?;

        let status = match tool.kind {
            ExtractorKind::SevenZip => Command::new(&tool.path)
                .args(["x", "-y"])
                .arg(format!("-o{}", temp_dir.display()))
                .arg(path)
                .output(),
            ExtractorKind::Unrar => Command::new(&tool.path)
                .args(["x", "-y"])
                .arg(path)
                .arg(format!("{}\\", temp_dir.display()))
                .output(),
        }
        .map_err(|e| format!("Extractor failed: {e}"))?;

        if !status.status.success() {
            let _ = fs::remove_dir_all(&temp_dir);
            return Err("Failed extracting CBR archive (corrupted or unsupported RAR)".to_string());
        }

        let mut pages = Vec::new();
        collect_images(&temp_dir, &mut pages);
        pages.sort_by(|a, b| {
            let an = a.to_string_lossy();
            let bn = b.to_string_lossy();
            natural_cmp(&an, &bn)
        });

        if pages.is_empty() {
            let _ = fs::remove_dir_all(&temp_dir);
            return Err("CBR archive contains no supported images (PNG/JPEG/WebP)".to_string());
        }

        Ok(Self { temp_dir, pages })
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub fn page_name(&self, index: usize) -> Option<String> {
        self.pages
            .get(index)
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
    }

    pub fn render_page(&self, index: usize) -> Result<egui::ColorImage, String> {
        let p = self
            .pages
            .get(index)
            .ok_or_else(|| format!("Page index {index} out of range"))?;
        let img = ImageReader::open(p)
            .map_err(|e| format!("Open image failed: {e}"))?
            .with_guessed_format()
            .map_err(|e| format!("Image format detection failed: {e}"))?
            .decode()
            .map_err(|e| format!("Image decode failed: {e}"))?
            .to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        Ok(egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
    }
}

impl Drop for CbrBook {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.temp_dir);
    }
}

enum ExtractorKind {
    SevenZip,
    Unrar,
}

struct Extractor {
    kind: ExtractorKind,
    path: PathBuf,
}

fn find_extractor() -> Option<Extractor> {
    let candidates = [
        (ExtractorKind::SevenZip, "7z"),
        (ExtractorKind::SevenZip, r"C:\Program Files\7-Zip\7z.exe"),
        (
            ExtractorKind::SevenZip,
            r"C:\Program Files (x86)\7-Zip\7z.exe",
        ),
        (ExtractorKind::Unrar, "unrar"),
        (ExtractorKind::Unrar, r"C:\Program Files\WinRAR\UnRAR.exe"),
    ];
    for (kind, path) in candidates {
        let p = PathBuf::from(path);
        if p.is_file() {
            return Some(Extractor { kind, path: p });
        }
        if Command::new(path).arg("--help").output().is_ok() {
            return Some(Extractor { kind, path: p });
        }
    }
    None
}

fn collect_images(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_images(&p, out);
        } else if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
            if IMAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) {
                out.push(p);
            }
        }
    }
}
