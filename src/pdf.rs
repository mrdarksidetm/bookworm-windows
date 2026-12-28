// Low-RAM PDF reader backed by PDFium (no WebView2, no Chromium JS engine).
// Renders strictly one page at a time so memory stays flat on large PDFs.

use std::cell::RefCell;
use std::path::Path;

use eframe::egui;
use pdfium_render::prelude::*;

thread_local! {
    static PDFIUM_INSTANCE: RefCell<Option<Result<&'static Pdfium, String>>> = const { RefCell::new(None) };
}

fn get_pdfium() -> Result<&'static Pdfium, String> {
    PDFIUM_INSTANCE.with(|cell| {
        let mut slot = cell.borrow_mut();
        if let Some(res) = slot.as_ref() {
            return res.clone();
        }

        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));

        let bindings = if let Some(dir) = exe_dir {
            Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&dir))
                .or_else(|_| Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path("./")))
                .or_else(|_| Pdfium::bind_to_system_library())
        } else {
            Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path("./"))
                .or_else(|_| Pdfium::bind_to_system_library())
        }
        .map_err(|e| format!("PDFium library (pdfium.dll) not available: {e}"));

        let res = bindings.map(|b| &*Box::leak(Box::new(Pdfium::new(b))));
        *slot = Some(res.clone());
        res
    })
}

pub struct PdfBook {
    path: String,
    page_count: usize,
}

impl PdfBook {
    pub fn open(path: &Path) -> Result<Self, String> {
        let pdfium = get_pdfium()?;
        let doc = pdfium
            .load_pdf_from_file(path, None)
            .map_err(|e| format!("Failed to open PDF: {e}"))?;
        let page_count = doc.pages().len() as usize;
        if page_count == 0 {
            return Err("PDF contains no pages".to_string());
        }
        Ok(Self {
            path: path.to_string_lossy().to_string(),
            page_count,
        })
    }

    pub fn page_count_only(path: &Path) -> Result<usize, String> {
        Ok(Self::open(path)?.page_count)
    }

    pub fn page_count(&self) -> usize {
        self.page_count
    }

    pub fn render_page(&self, page_index: usize, target_width: i32) -> Result<egui::ColorImage, String> {
        let rgba = self.render_page_dynamic(page_index, target_width)?.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        Ok(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
    }

    pub fn render_page_dynamic(
        &self,
        page_index: usize,
        target_width: i32,
    ) -> Result<image::DynamicImage, String> {
        let pdfium = get_pdfium()?;
        let doc = pdfium
            .load_pdf_from_file(&self.path, None)
            .map_err(|e| format!("Failed to reload PDF: {e}"))?;
        let idx = page_index
            .try_into()
            .map_err(|_| "Page index out of bounds".to_string())?;
        let page = doc
            .pages()
            .get(idx)
            .map_err(|e| format!("Page {} unavailable: {e}", page_index + 1))?;

        let clamped_w = target_width.clamp(160, 2200);
        let config = PdfRenderConfig::new()
            .set_target_width(clamped_w)
            .set_maximum_height(2600);

        let bitmap = page
            .render_with_config(&config)
            .map_err(|e| format!("Failed rendering page {}: {e}", page_index + 1))?;

        Ok(bitmap.as_image())
    }
}
