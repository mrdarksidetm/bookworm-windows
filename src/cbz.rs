// Lazy CBZ comic archive reader: extracts and decodes only the active page.

use std::cmp::Ordering;
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::Path;

use eframe::egui;
use image::ImageReader;
use zip::ZipArchive;

const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp"];
const MAX_PAGE_BYTES: u64 = 20 * 1024 * 1024;

pub struct CbzBook {
    archive: ZipArchive<File>,
    pages: Vec<String>,
}

impl CbzBook {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("Failed to open CBZ: {e}"))?;
        let archive = ZipArchive::new(file).map_err(|e| format!("Invalid CBZ ZIP: {e}"))?;

        let mut pages: Vec<String> = (0..archive.len())
            .filter_map(|i| {
                let name = archive.name_for_index(i)?.to_string();
                let lower = name.to_ascii_lowercase();
                let is_img = IMAGE_EXTENSIONS
                    .iter()
                    .any(|ext| lower.ends_with(&format!(".{ext}")));
                if is_img && !lower.contains("__macosx/") {
                    Some(name)
                } else {
                    None
                }
            })
            .collect();

        pages.sort_by(|a, b| natural_cmp(a, b));
        if pages.is_empty() {
            return Err("CBZ archive contains no supported images (PNG/JPEG/WebP)".to_string());
        }
        Ok(Self { archive, pages })
    }

    pub fn page_count_only(path: &Path) -> Result<usize, String> {
        Ok(Self::open(path)?.pages.len())
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub fn page_name(&self, index: usize) -> Option<&str> {
        self.pages.get(index).map(|s| s.as_str())
    }

    pub fn render_page(&mut self, index: usize) -> Result<egui::ColorImage, String> {
        let rgba = self.decode_page_image(index)?.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        Ok(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
    }

    pub fn decode_page_image(&mut self, index: usize) -> Result<image::DynamicImage, String> {
        let entry_name = self
            .pages
            .get(index)
            .ok_or_else(|| format!("Page index {index} out of range"))?
            .clone();

        let mut entry = self
            .archive
            .by_name(&entry_name)
            .map_err(|e| format!("Failed opening {entry_name}: {e}"))?;

        if entry.size() > MAX_PAGE_BYTES {
            return Err("Comic page image exceeds 20 MB safety cap".to_string());
        }

        let mut buf = Vec::with_capacity(entry.size() as usize);
        entry
            .read_to_end(&mut buf)
            .map_err(|e| format!("Failed reading {entry_name}: {e}"))?;

        ImageReader::new(Cursor::new(buf))
            .with_guessed_format()
            .map_err(|e| format!("Image format detection failed: {e}"))?
            .decode()
            .map_err(|e| format!("Image decode failed: {e}"))
    }
}

pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();

    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ac), Some(bc)) if ac.is_ascii_digit() && bc.is_ascii_digit() => {
                let mut an = String::new();
                while let Some(c) = ai.peek().copied() {
                    if c.is_ascii_digit() {
                        an.push(c);
                        ai.next();
                    } else {
                        break;
                    }
                }
                let mut bn = String::new();
                while let Some(c) = bi.peek().copied() {
                    if c.is_ascii_digit() {
                        bn.push(c);
                        bi.next();
                    } else {
                        break;
                    }
                }
                let av = an.trim_start_matches('0');
                let bv = bn.trim_start_matches('0');
                let ord = av.len().cmp(&bv.len()).then_with(|| av.cmp(bv));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(ac), Some(bc)) => {
                let ord = ac
                    .to_ascii_lowercase()
                    .cmp(&bc.to_ascii_lowercase());
                if ord != Ordering::Equal {
                    return ord;
                }
                ai.next();
                bi.next();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_sort_orders_numeric_pages() {
        let mut names = vec!["page_10.jpg", "page_2.jpg", "page_1.jpg"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, vec!["page_1.jpg", "page_2.jpg", "page_10.jpg"]);
    }
}
