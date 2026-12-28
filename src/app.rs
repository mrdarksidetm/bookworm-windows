// Copyright 2026 Abhijeet Yadav (mrdarksidetm)

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui;

use crate::cbz::CbzBook;
use crate::db::{BookRecord, BookmarkRecord, LibraryDb};
use crate::diag::{has_saved_error_log, open_error_log, Diagnostics};
use crate::epub::{ChapterEntry, EpubBook};
use crate::fb2::Fb2Book;
use crate::pdf::PdfBook;
use crate::text_extract::TextBlock;
use crate::updater::{
    check_for_updates_async, download_msi_async, launch_msi_installer, UpdateEvent, UpdateInfo,
};

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReaderTheme {
    Light,
    Sepia,
    Dark,
}

impl ReaderTheme {
    fn key(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Sepia => "sepia",
            Self::Dark => "dark",
        }
    }

    fn from_key(key: &str) -> Self {
        match key {
            "light" => Self::Light,
            "sepia" => Self::Sepia,
            _ => Self::Dark,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Sepia => "Sepia",
            Self::Dark => "Dark",
        }
    }

    fn apply(self, ctx: &egui::Context) {
        let mut visuals = match self {
            Self::Light => egui::Visuals::light(),
            Self::Sepia => {
                let mut v = egui::Visuals::light();
                v.panel_fill = egui::Color32::from_rgb(244, 236, 216);
                v.window_fill = egui::Color32::from_rgb(244, 236, 216);
                v.extreme_bg_color = egui::Color32::from_rgb(235, 224, 198);
                v.faint_bg_color = egui::Color32::from_rgb(239, 230, 207);
                v
            }
            Self::Dark => egui::Visuals::dark(),
        };
        visuals.window_corner_radius = egui::CornerRadius::same(8);
        ctx.set_visuals(visuals);
    }

    fn text_color(self) -> egui::Color32 {
        match self {
            Self::Light => egui::Color32::from_rgb(28, 28, 30),
            Self::Sepia => egui::Color32::from_rgb(68, 52, 34),
            Self::Dark => egui::Color32::from_rgb(228, 228, 232),
        }
    }
}

enum ActiveSource {
    Epub(EpubBook),
    Fb2,
    Pdf(PdfBook),
    Cbz(CbzBook),
}

struct ActiveReader {
    book_id: i64,
    title: String,
    author: String,
    chapters: Vec<ChapterEntry>,
    chapter_index: usize,
    blocks: Vec<TextBlock>,
    page_texture: Option<egui::TextureHandle>,
    pdf_zoom: f32,
    manga_rtl: bool,
    bookmarks: Vec<BookmarkRecord>,
    source: ActiveSource,
    show_sidebar: bool,
    sidebar_tab: SidebarTab,
    scroll_to_top: bool,
}

impl ActiveReader {
    fn is_image_mode(&self) -> bool {
        matches!(self.source, ActiveSource::Pdf(_) | ActiveSource::Cbz(_))
    }

    fn is_pdf(&self) -> bool {
        matches!(self.source, ActiveSource::Pdf(_))
    }

    fn is_cbz(&self) -> bool {
        matches!(self.source, ActiveSource::Cbz(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SidebarTab {
    Contents,
    Bookmarks,
}

enum UpdateState {
    Idle,
    Checking,
    Available(UpdateInfo),
    Downloading {
        version: String,
        downloaded: u64,
        total: u64,
    },
}

pub struct BookwormApp {
    db: Option<LibraryDb>,
    books: Vec<BookRecord>,
    search: String,
    theme: ReaderTheme,
    font_size: f32,
    list_view: bool,
    status: String,
    active_reader: Option<ActiveReader>,
    update_tx: Sender<UpdateEvent>,
    update_rx: Receiver<UpdateEvent>,
    update_state: UpdateState,
    auto_update_started: bool,
    diag: Diagnostics,
    startup_ms: Option<u128>,
}

impl BookwormApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_file: Option<PathBuf>,
        mut diag: Diagnostics,
    ) -> Self {
        let (db, books, theme, font_size, status) = match LibraryDb::open_default() {
            Ok(db) => {
                diag.mark("db_opened");
                let theme = db
                    .get_pref("theme")
                    .map(|k| ReaderTheme::from_key(&k))
                    .unwrap_or(ReaderTheme::Dark);
                let font_size = db
                    .get_pref("font_size")
                    .and_then(|s| s.parse::<f32>().ok())
                    .map(|s| s.clamp(13.0, 30.0))
                    .unwrap_or(18.0);
                let books = db.list_books().unwrap_or_default();
                let count = books.len();
                (
                    Some(db),
                    books,
                    theme,
                    font_size,
                    format!("Library ready · {count} book(s)"),
                )
            }
            Err(err) => {
                let msg = format!("Database error: {err}");
                diag.record_error("db_open", &msg);
                (None, Vec::new(), ReaderTheme::Dark, 18.0, msg)
            }
        };

        theme.apply(&cc.egui_ctx);

        let (update_tx, update_rx) = mpsc::channel();

        let mut app = Self {
            db,
            books,
            search: String::new(),
            theme,
            font_size,
            list_view: false,
            status,
            active_reader: None,
            update_tx,
            update_rx,
            update_state: UpdateState::Idle,
            auto_update_started: false,
            diag,
            startup_ms: None,
        };

        if let Some(path) = initial_file {
            app.import_and_open(&cc.egui_ctx, path);
        }

        app
    }

    fn trigger_update_check(&mut self, ctx: &egui::Context, manual: bool) {
        if matches!(
            self.update_state,
            UpdateState::Checking | UpdateState::Downloading { .. }
        ) {
            return;
        }
        self.update_state = UpdateState::Checking;
        if manual {
            self.status = "Checking for updates...".to_string();
        }
        check_for_updates_async(APP_VERSION, self.update_tx.clone(), ctx.clone());
    }

    fn poll_update_events(&mut self, ctx: &egui::Context) {
        while let Ok(evt) = self.update_rx.try_recv() {
            match evt {
                UpdateEvent::UpToDate => {
                    self.update_state = UpdateState::Idle;
                    if self.status == "Checking for updates..." {
                        self.status = format!("Up to date (v{APP_VERSION})");
                    }
                }
                UpdateEvent::Available(info) => {
                    self.status = format!("Update available: v{}", info.version);
                    self.update_state = UpdateState::Available(info);
                }
                UpdateEvent::Progress { downloaded, total } => {
                    if let UpdateState::Downloading {
                        downloaded: d,
                        total: t,
                        ..
                    } = &mut self.update_state
                    {
                        *d = downloaded;
                        *t = total;
                    }
                }
                UpdateEvent::Downloaded(msi_path) => {
                    self.update_state = UpdateState::Idle;
                    match launch_msi_installer(&msi_path) {
                        Ok(()) => {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        Err(err) => {
                            self.status = format!("Installer launch failed: {err}");
                        }
                    }
                }
                UpdateEvent::Error(err) => {
                    self.update_state = UpdateState::Idle;
                    self.status = err;
                }
            }
        }
    }

    fn reload_books(&mut self) {
        if let Some(db) = &self.db {
            match db.search_books(&self.search) {
                Ok(list) => self.books = list,
                Err(err) => self.status = format!("Search failed: {err}"),
            }
        }
    }

    fn set_theme(&mut self, ctx: &egui::Context, theme: ReaderTheme) {
        self.theme = theme;
        theme.apply(ctx);
        if let Some(db) = &self.db {
            let _ = db.set_pref("theme", theme.key());
        }
    }

    fn set_font_size(&mut self, size: f32) {
        let clamped = size.clamp(13.0, 30.0);
        self.font_size = clamped;
        if let Some(db) = &self.db {
            let _ = db.set_pref("font_size", &format!("{clamped:.0}"));
        }
    }

    fn add_books_dialog(&mut self) {
        let files = rfd::FileDialog::new()
            .set_title("Add eBooks to Library")
            .add_filter(
                "Supported eBooks",
                &["epub", "pdf", "fb2", "cbz", "mobi", "prc"],
            )
            .pick_files();

        if let Some(paths) = files {
            self.import_paths(paths);
        }
    }

    fn import_paths(&mut self, paths: Vec<PathBuf>) {
        let Some(db) = &self.db else {
            self.status = "Library database is unavailable".to_string();
            return;
        };

        let mut added = 0usize;
        let mut errors = Vec::new();
        for path in paths {
            match db.add_book_from_path(&path) {
                Ok(Some(_)) => added += 1,
                Ok(None) => {}
                Err(err) => errors.push(format!("{}: {err}", path.display())),
            }
        }

        self.reload_books();
        if errors.is_empty() {
            self.status = format!("Imported {added} book(s)");
        } else {
            self.status = format!("Imported {added}, {} failed", errors.len());
        }
    }

    fn import_and_open(&mut self, ctx: &egui::Context, path: PathBuf) {
        let Some(db) = &self.db else {
            return;
        };
        if let Ok(Some(id)) = db.add_book_from_path(&path) {
            self.reload_books();
            if let Some(book) = self.books.iter().find(|b| b.id == id).cloned() {
                self.open_book(ctx, &book);
            }
        }
    }

    fn open_book(&mut self, ctx: &egui::Context, book: &BookRecord) {
        let path = Path::new(&book.path);
        if !path.is_file() {
            self.status = format!("File not found: {}", book.path);
            return;
        }

        let bookmarks = self
            .db
            .as_ref()
            .and_then(|db| db.list_bookmarks(book.id).ok())
            .unwrap_or_default();

        match book.format.as_str() {
            "epub" => match EpubBook::open(path) {
                Ok(mut epub) => {
                    let total = epub.metadata.chapters.len();
                    let start_idx =
                        (book.current_page.max(0) as usize).min(total.saturating_sub(1));
                    let blocks = match epub.read_chapter(start_idx) {
                        Ok(b) => b,
                        Err(err) => {
                            self.status = format!("Chapter load failed: {err}");
                            return;
                        }
                    };
                    let title = epub
                        .metadata
                        .title
                        .clone()
                        .unwrap_or_else(|| book.title.clone());
                    let author = epub
                        .metadata
                        .author
                        .clone()
                        .unwrap_or_else(|| book.author.clone());
                    let chapters = epub.metadata.chapters.clone();
                    if let Some(db) = &self.db {
                        let _ = db.update_progress(book.id, start_idx, total);
                    }
                    self.active_reader = Some(ActiveReader {
                        book_id: book.id,
                        title: title.clone(),
                        author,
                        chapters,
                        chapter_index: start_idx,
                        blocks,
                        page_texture: None,
                        pdf_zoom: 1.0,
                        manga_rtl: false,
                        bookmarks,
                        source: ActiveSource::Epub(epub),
                        show_sidebar: false,
                        sidebar_tab: SidebarTab::Contents,
                        scroll_to_top: true,
                    });
                    self.status = format!("Reading: {title} ({}/{total})", start_idx + 1);
                }
                Err(err) => self.status = format!("Cannot open EPUB: {err}"),
            },
            "fb2" => match Fb2Book::open(path) {
                Ok(fb2) => {
                    let title = fb2.title.unwrap_or_else(|| book.title.clone());
                    let author = fb2.author.unwrap_or_else(|| book.author.clone());
                    if let Some(db) = &self.db {
                        let _ = db.update_progress(book.id, 0, 1);
                    }
                    self.active_reader = Some(ActiveReader {
                        book_id: book.id,
                        title: title.clone(),
                        author,
                        chapters: vec![ChapterEntry {
                            title: title.clone(),
                            zip_path: String::new(),
                        }],
                        chapter_index: 0,
                        blocks: fb2.blocks,
                        page_texture: None,
                        pdf_zoom: 1.0,
                        manga_rtl: false,
                        bookmarks,
                        source: ActiveSource::Fb2,
                        show_sidebar: false,
                        sidebar_tab: SidebarTab::Contents,
                        scroll_to_top: true,
                    });
                    self.status = format!("Reading: {title}");
                }
                Err(err) => self.status = format!("Cannot open FB2: {err}"),
            },
            "pdf" => match PdfBook::open(path) {
                Ok(pdf) => {
                    let total = pdf.page_count();
                    let start_idx =
                        (book.current_page.max(0) as usize).min(total.saturating_sub(1));
                    let target_w = 1000;
                    let img = match pdf.render_page(start_idx, target_w) {
                        Ok(i) => i,
                        Err(err) => {
                            self.status = format!("PDF render failed: {err}");
                            return;
                        }
                    };
                    let tex = ctx.load_texture("active_page", img, egui::TextureOptions::LINEAR);
                    let chapters = (0..total)
                        .map(|i| ChapterEntry {
                            title: format!("Page {}", i + 1),
                            zip_path: String::new(),
                        })
                        .collect();
                    if let Some(db) = &self.db {
                        let _ = db.update_progress(book.id, start_idx, total);
                    }
                    self.active_reader = Some(ActiveReader {
                        book_id: book.id,
                        title: book.title.clone(),
                        author: book.author.clone(),
                        chapters,
                        chapter_index: start_idx,
                        blocks: Vec::new(),
                        page_texture: Some(tex),
                        pdf_zoom: 1.0,
                        manga_rtl: false,
                        bookmarks,
                        source: ActiveSource::Pdf(pdf),
                        show_sidebar: false,
                        sidebar_tab: SidebarTab::Contents,
                        scroll_to_top: true,
                    });
                    self.status = format!("Reading PDF: {} ({}/{total})", book.title, start_idx + 1);
                }
                Err(err) => self.status = format!("Cannot open PDF: {err}"),
            },
            "cbz" => match CbzBook::open(path) {
                Ok(mut cbz) => {
                    let total = cbz.page_count();
                    let start_idx =
                        (book.current_page.max(0) as usize).min(total.saturating_sub(1));
                    let img = match cbz.render_page(start_idx) {
                        Ok(i) => i,
                        Err(err) => {
                            self.status = format!("CBZ render failed: {err}");
                            return;
                        }
                    };
                    let tex = ctx.load_texture("active_page", img, egui::TextureOptions::LINEAR);
                    let chapters = (0..total)
                        .map(|i| ChapterEntry {
                            title: cbz
                                .page_name(i)
                                .map(|n| format!("{} · {}", i + 1, n))
                                .unwrap_or_else(|| format!("Page {}", i + 1)),
                            zip_path: String::new(),
                        })
                        .collect();
                    if let Some(db) = &self.db {
                        let _ = db.update_progress(book.id, start_idx, total);
                    }
                    self.active_reader = Some(ActiveReader {
                        book_id: book.id,
                        title: book.title.clone(),
                        author: book.author.clone(),
                        chapters,
                        chapter_index: start_idx,
                        blocks: Vec::new(),
                        page_texture: Some(tex),
                        pdf_zoom: 1.0,
                        manga_rtl: false,
                        bookmarks,
                        source: ActiveSource::Cbz(cbz),
                        show_sidebar: false,
                        sidebar_tab: SidebarTab::Contents,
                        scroll_to_top: true,
                    });
                    self.status = format!("Reading CBZ: {} ({}/{total})", book.title, start_idx + 1);
                }
                Err(err) => self.status = format!("Cannot open CBZ: {err}"),
            },
            other => {
                self.status = format!(
                    "{} reader is scheduled next (EPUB, FB2, PDF & CBZ ready now).",
                    other.to_uppercase()
                );
            }
        }
    }

    fn close_reader(&mut self) {
        // Dropping active_reader frees chapter blocks, ZIP handles & GPU page texture immediately.
        self.active_reader = None;
        self.reload_books();
        self.status = format!("Library ready · {} book(s)", self.books.len());
    }

    fn go_to_chapter(&mut self, ctx: &egui::Context, index: usize) {
        let Some(reader) = self.active_reader.as_mut() else {
            return;
        };
        let total = reader.chapters.len();
        if index >= total {
            return;
        }
        let result = match &mut reader.source {
            ActiveSource::Epub(epub) => epub.read_chapter(index).map(|blocks| {
                reader.blocks = blocks;
            }),
            ActiveSource::Fb2 => Ok(()),
            ActiveSource::Pdf(pdf) => {
                let target_w = (1000.0 * reader.pdf_zoom).round() as i32;
                pdf.render_page(index, target_w).map(|img| {
                    // Replaces previous texture handle, freeing old page RAM/VRAM immediately.
                    reader.page_texture =
                        Some(ctx.load_texture("active_page", img, egui::TextureOptions::LINEAR));
                })
            }
            ActiveSource::Cbz(cbz) => cbz.render_page(index).map(|img| {
                reader.page_texture =
                    Some(ctx.load_texture("active_page", img, egui::TextureOptions::LINEAR));
            }),
        };

        match result {
            Ok(()) => {
                reader.chapter_index = index;
                reader.scroll_to_top = true;
                let book_id = reader.book_id;
                let title = reader.title.clone();
                if let Some(db) = &self.db {
                    let _ = db.update_progress(book_id, index, total);
                }
                self.status = format!("Reading: {title} ({}/{total})", index + 1);
            }
            Err(err) => self.status = format!("Failed loading page: {err}"),
        }
    }

    fn rerender_pdf_page(&mut self, ctx: &egui::Context) {
        let Some(reader) = self.active_reader.as_mut() else {
            return;
        };
        if let ActiveSource::Pdf(pdf) = &reader.source {
            let target_w = (1000.0 * reader.pdf_zoom).round() as i32;
            match pdf.render_page(reader.chapter_index, target_w) {
                Ok(img) => {
                    reader.page_texture =
                        Some(ctx.load_texture("active_page", img, egui::TextureOptions::LINEAR));
                }
                Err(err) => self.status = format!("Zoom render failed: {err}"),
            }
        }
    }

    fn toggle_bookmark_current(&mut self) {
        let Some(reader) = self.active_reader.as_mut() else {
            return;
        };
        let label = reader
            .chapters
            .get(reader.chapter_index)
            .map(|c| c.title.clone())
            .unwrap_or_else(|| format!("Page {}", reader.chapter_index + 1));
        if let Some(db) = &self.db {
            if db
                .add_bookmark(reader.book_id, reader.chapter_index, &label)
                .is_ok()
            {
                if let Ok(list) = db.list_bookmarks(reader.book_id) {
                    reader.bookmarks = list;
                }
                self.status = format!("Bookmarked: {label}");
            }
        }
    }

    fn remove_book(&mut self, id: i64) {
        if let Some(db) = &self.db {
            match db.remove_book(id) {
                Ok(()) => {
                    self.status = "Removed book from library".to_string();
                    self.reload_books();
                }
                Err(err) => self.status = format!("Remove failed: {err}"),
            }
        }
    }

    fn render_theme_controls(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        for candidate in [ReaderTheme::Dark, ReaderTheme::Sepia, ReaderTheme::Light] {
            if ui
                .selectable_label(self.theme == candidate, candidate.label())
                .clicked()
            {
                self.set_theme(ctx, candidate);
            }
        }
    }

    fn render_update_banner(&mut self, ctx: &egui::Context) {
        let mut start_download: Option<UpdateInfo> = None;
        match &self.update_state {
            UpdateState::Available(info) => {
                egui::TopBottomPanel::top("update_banner").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong(format!("Update v{} available", info.version));
                        if ui.button("Install & Restart").clicked() {
                            start_download = Some(info.clone());
                        }
                    });
                });
            }
            UpdateState::Downloading {
                version,
                downloaded,
                total,
            } => {
                let ver = version.clone();
                let dl = *downloaded;
                let tot = *total;
                egui::TopBottomPanel::top("update_banner").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let dl_mb = dl as f64 / (1024.0 * 1024.0);
                        if tot > 0 {
                            let tot_mb = tot as f64 / (1024.0 * 1024.0);
                            let frac = (dl as f32 / tot as f32).clamp(0.0, 1.0);
                            ui.add(
                                egui::ProgressBar::new(frac)
                                    .desired_width(280.0)
                                    .text(format!(
                                        "Downloading v{ver}: {dl_mb:.1} / {tot_mb:.1} MB ({:.0}%)",
                                        frac * 100.0
                                    )),
                            );
                        } else {
                            ui.label(format!("Downloading Bookworm v{ver}: {dl_mb:.1} MB..."));
                        }
                    });
                });
            }
            _ => {}
        }
        if let Some(info) = start_download {
            self.update_state = UpdateState::Downloading {
                version: info.version.clone(),
                downloaded: 0,
                total: 0,
            };
            self.status = format!("Downloading v{}...", info.version);
            download_msi_async(info, self.update_tx.clone(), ctx.clone());
        }
    }

    fn render_library_top_bar(&mut self, ctx: &egui::Context) {
        let mut check_updates = false;
        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading("Bookworm");
                ui.separator();

                if ui.button("+ Add Book").clicked() {
                    self.add_books_dialog();
                }

                ui.add_space(8.0);
                let search_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Search title or author...")
                        .desired_width(220.0),
                );
                if search_resp.changed() {
                    self.reload_books();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Check Updates").clicked() {
                        check_updates = true;
                    }
                    let next_view = if self.list_view { "Grid" } else { "List" };
                    if ui.button(next_view).clicked() {
                        self.list_view = !self.list_view;
                    }
                    ui.separator();
                    self.render_theme_controls(ctx, ui);
                });
            });
            ui.add_space(4.0);
        });
        if check_updates {
            self.trigger_update_check(ctx, true);
        }
    }

    fn render_reader_top_bar(&mut self, ctx: &egui::Context) {
        let mut go_back = false;
        let mut toggle_sidebar = false;
        let mut add_bm = false;
        let mut new_font_size = None;
        let mut pdf_zoom_delta = 0.0_f32;
        let mut toggle_rtl = false;

        let (title, pos, total, is_pdf, is_cbz, rtl) = match &self.active_reader {
            Some(r) => (
                r.title.clone(),
                r.chapter_index + 1,
                r.chapters.len(),
                r.is_pdf(),
                r.is_cbz(),
                r.manga_rtl,
            ),
            None => return,
        };

        egui::TopBottomPanel::top("reader_top_bar").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("← Library").clicked() {
                    go_back = true;
                }
                if ui.button("Contents").clicked() {
                    toggle_sidebar = true;
                }
                if ui.button("★ Bookmark").clicked() {
                    add_bm = true;
                }
                ui.separator();
                ui.label(egui::RichText::new(title).strong());
                ui.label(
                    egui::RichText::new(format!("({pos}/{total})"))
                        .small()
                        .weak(),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if is_pdf {
                        if ui.button("Zoom +").clicked() {
                            pdf_zoom_delta = 0.2;
                        }
                        if ui.button("Zoom -").clicked() {
                            pdf_zoom_delta = -0.2;
                        }
                    } else if is_cbz {
                        let lbl = if rtl { "RTL: On" } else { "RTL: Off" };
                        if ui.selectable_label(rtl, lbl).clicked() {
                            toggle_rtl = true;
                        }
                    } else {
                        if ui.button("A+").clicked() {
                            new_font_size = Some(self.font_size + 2.0);
                        }
                        if ui.button("A-").clicked() {
                            new_font_size = Some(self.font_size - 2.0);
                        }
                    }
                    ui.separator();
                    self.render_theme_controls(ctx, ui);
                });
            });
            ui.add_space(4.0);
        });

        if let Some(sz) = new_font_size {
            self.set_font_size(sz);
        }
        if pdf_zoom_delta != 0.0 {
            if let Some(r) = self.active_reader.as_mut() {
                r.pdf_zoom = (r.pdf_zoom + pdf_zoom_delta).clamp(0.6, 2.2);
            }
            self.rerender_pdf_page(ctx);
        }
        if toggle_rtl {
            if let Some(r) = self.active_reader.as_mut() {
                r.manga_rtl = !r.manga_rtl;
            }
        }
        if add_bm {
            self.toggle_bookmark_current();
        }
        if toggle_sidebar {
            if let Some(r) = self.active_reader.as_mut() {
                r.show_sidebar = !r.show_sidebar;
            }
        }
        if go_back {
            self.close_reader();
        }
    }

    fn render_status_bar(&self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&self.status).small());
                if has_saved_error_log() && ui.small_button("⚠ Open Error Log").clicked() {
                    open_error_log();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let startup_lbl = self
                        .startup_ms
                        .map(|ms| format!("Startup: {ms} ms · "))
                        .unwrap_or_default();
                    ui.label(
                        egui::RichText::new(format!(
                            "{startup_lbl}v{APP_VERSION} · Pure Rust · Zero WebView2 · Abhijeet Yadav"
                        ))
                        .small()
                        .weak(),
                    );
                });
            });
        });
    }

    fn render_reader_view(&mut self, ctx: &egui::Context) {
        let (prev_key, next_key, esc_key, bm_key) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::Escape),
                i.modifiers.ctrl && i.key_pressed(egui::Key::B),
            )
        });

        if esc_key {
            self.close_reader();
            return;
        }
        if bm_key {
            self.toggle_bookmark_current();
        }

        let mut target_chapter: Option<usize> = None;
        let mut delete_bm_id: Option<i64> = None;

        if let Some(r) = &self.active_reader {
            let (step_back, step_fwd) = if r.manga_rtl {
                (next_key, prev_key)
            } else {
                (prev_key, next_key)
            };
            if step_back && r.chapter_index > 0 {
                target_chapter = Some(r.chapter_index - 1);
            } else if step_fwd && r.chapter_index + 1 < r.chapters.len() {
                target_chapter = Some(r.chapter_index + 1);
            }
        }

        if let Some(reader) = self.active_reader.as_mut() {
            if reader.show_sidebar {
                egui::SidePanel::left("reader_sidebar")
                    .default_width(250.0)
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.selectable_value(
                                &mut reader.sidebar_tab,
                                SidebarTab::Contents,
                                "Contents",
                            );
                            ui.selectable_value(
                                &mut reader.sidebar_tab,
                                SidebarTab::Bookmarks,
                                format!("Bookmarks ({})", reader.bookmarks.len()),
                            );
                        });
                        ui.separator();

                        egui::ScrollArea::vertical().show(ui, |ui| match reader.sidebar_tab {
                            SidebarTab::Contents => {
                                for (idx, ch) in reader.chapters.iter().enumerate() {
                                    let active = idx == reader.chapter_index;
                                    if ui.selectable_label(active, &ch.title).clicked() {
                                        target_chapter = Some(idx);
                                    }
                                }
                            }
                            SidebarTab::Bookmarks => {
                                if reader.bookmarks.is_empty() {
                                    ui.weak("No bookmarks yet. Press Ctrl+B to add one.");
                                }
                                for bm in &reader.bookmarks {
                                    ui.horizontal(|ui| {
                                        if ui.button(&bm.label).clicked() {
                                            target_chapter =
                                                Some(bm.chapter_index.max(0) as usize);
                                        }
                                        if ui.small_button("×").clicked() {
                                            delete_bm_id = Some(bm.id);
                                        }
                                    });
                                }
                            }
                        });
                    });
            }

            let cur_idx = reader.chapter_index;
            let total = reader.chapters.len();
            egui::TopBottomPanel::bottom("reader_nav_bar").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(cur_idx > 0, egui::Button::new("← Previous"))
                        .clicked()
                    {
                        target_chapter = Some(cur_idx - 1);
                    }
                    let progress = if total == 0 {
                        0.0
                    } else {
                        ((cur_idx + 1) as f32 / total as f32).clamp(0.0, 1.0)
                    };
                    ui.add(
                        egui::ProgressBar::new(progress)
                            .desired_width(ui.available_width() - 105.0)
                            .text(format!("{} of {}", cur_idx + 1, total)),
                    );
                    if ui
                        .add_enabled(cur_idx + 1 < total, egui::Button::new("Next →"))
                        .clicked()
                    {
                        target_chapter = Some(cur_idx + 1);
                    }
                });
            });

            let text_color = self.theme.text_color();
            let font_size = self.font_size;
            let scroll_top = std::mem::take(&mut reader.scroll_to_top);
            let is_image_mode = reader.is_image_mode();

            egui::CentralPanel::default().show(ctx, |ui| {
                let mut scroll = egui::ScrollArea::both().auto_shrink([false, false]);
                if scroll_top {
                    scroll = scroll.vertical_scroll_offset(0.0);
                }
                scroll.show(ui, |ui| {
                    if is_image_mode {
                        if let Some(tex) = &reader.page_texture {
                            let tex_size = tex.size_vec2();
                            let max_w = ui.available_width().max(200.0);
                            let scale = if reader.is_pdf() {
                                (max_w / tex_size.x).min(reader.pdf_zoom.max(0.6))
                            } else {
                                let max_h = ui.available_height().max(200.0);
                                (max_w / tex_size.x).min(max_h / tex_size.y)
                            };
                            let draw_size = tex_size * scale;
                            ui.vertical_centered(|ui| {
                                ui.add_space(8.0);
                                ui.image((tex.id(), draw_size));
                                ui.add_space(8.0);
                            });
                        }
                    } else {
                        let avail = ui.available_width();
                        let col_width = avail.min(720.0);
                        let side_pad = ((avail - col_width) * 0.5).max(16.0);
                        ui.add_space(24.0);
                        ui.horizontal(|ui| {
                            ui.add_space(side_pad);
                            ui.allocate_ui(egui::vec2(col_width, ui.available_height()), |ui| {
                                if reader.chapter_index == 0 {
                                    ui.label(
                                        egui::RichText::new(&reader.title)
                                            .size(font_size + 10.0)
                                            .strong()
                                            .color(text_color),
                                    );
                                    ui.label(
                                        egui::RichText::new(&reader.author)
                                            .size(font_size - 2.0)
                                            .weak(),
                                    );
                                    ui.add_space(16.0);
                                    ui.separator();
                                    ui.add_space(16.0);
                                }

                                for block in &reader.blocks {
                                    match block {
                                        TextBlock::Heading { level, text } => {
                                            let boost = match level {
                                                1 => 9.0,
                                                2 => 6.0,
                                                3 => 3.5,
                                                _ => 2.0,
                                            };
                                            ui.add_space(12.0);
                                            ui.label(
                                                egui::RichText::new(text)
                                                    .size(font_size + boost)
                                                    .strong()
                                                    .color(text_color),
                                            );
                                            ui.add_space(8.0);
                                        }
                                        TextBlock::Paragraph(text) => {
                                            ui.label(
                                                egui::RichText::new(text)
                                                    .size(font_size)
                                                    .color(text_color),
                                            );
                                            ui.add_space(10.0);
                                        }
                                        TextBlock::Quote(text) => {
                                            ui.indent("quote", |ui| {
                                                ui.label(
                                                    egui::RichText::new(text)
                                                        .size(font_size - 1.0)
                                                        .italics()
                                                        .color(text_color),
                                                );
                                            });
                                            ui.add_space(8.0);
                                        }
                                        TextBlock::ListItem(text) => {
                                            ui.indent("list_item", |ui| {
                                                ui.label(
                                                    egui::RichText::new(format!("• {text}"))
                                                        .size(font_size)
                                                        .color(text_color),
                                                );
                                            });
                                            ui.add_space(4.0);
                                        }
                                    }
                                }
                                ui.add_space(48.0);
                            });
                        });
                    }
                });
            });
        }

        if let Some(bm_id) = delete_bm_id {
            if let (Some(db), Some(reader)) = (&self.db, self.active_reader.as_mut()) {
                let _ = db.delete_bookmark(bm_id);
                if let Ok(list) = db.list_bookmarks(reader.book_id) {
                    reader.bookmarks = list;
                }
            }
        }
        if let Some(idx) = target_chapter {
            self.go_to_chapter(ctx, idx);
        }
    }

    fn render_library(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        if self.books.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(120.0);
                ui.heading("Your library is empty");
                ui.add_space(8.0);
                ui.label("Drop EPUB, PDF, FB2, or CBZ files here, or click \"+ Add Book\".");
                ui.add_space(16.0);
                if ui.button("+ Add Your First Book").clicked() {
                    self.add_books_dialog();
                }
            });
            return;
        }

        let mut open_book: Option<BookRecord> = None;
        let mut remove_id: Option<i64> = None;

        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.list_view {
                for book in &self.books {
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.strong(&book.title).on_hover_text(&book.path);
                                ui.label(
                                    egui::RichText::new(if book.total_pages > 0 {
                                        format!(
                                            "{} · {} · {}/{} ({}%)",
                                            book.author,
                                            book.format.to_uppercase(),
                                            (book.current_page + 1).min(book.total_pages),
                                            book.total_pages,
                                            book.progress_percent
                                        )
                                    } else {
                                        format!(
                                            "{} · {} · {}%",
                                            book.author,
                                            book.format.to_uppercase(),
                                            book.progress_percent
                                        )
                                    })
                                    .small()
                                    .weak(),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("Remove").clicked() {
                                        remove_id = Some(book.id);
                                    }
                                    if ui.small_button("Read").clicked() {
                                        open_book = Some(book.clone());
                                    }
                                },
                            );
                        });
                    });
                }
            } else {
                ui.horizontal_wrapped(|ui| {
                    for book in &self.books {
                        ui.allocate_ui(egui::vec2(200.0, 220.0), |ui| {
                            ui.group(|ui| {
                                ui.set_min_size(egui::vec2(184.0, 204.0));
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(book.format.to_uppercase())
                                            .small()
                                            .strong(),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(egui::RichText::new(&book.title).strong())
                                        .on_hover_text(&book.path);
                                    ui.label(egui::RichText::new(&book.author).small().weak());
                                    ui.add_space(10.0);
                                    let progress =
                                        (book.progress_percent as f32 / 100.0).clamp(0.0, 1.0);
                                    ui.add(egui::ProgressBar::new(progress).show_percentage());
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        if ui.small_button("Read").clicked() {
                                            open_book = Some(book.clone());
                                        }
                                        if ui.small_button("Remove").clicked() {
                                            remove_id = Some(book.id);
                                        }
                                    });
                                });
                            });
                        });
                    }
                });
            }
        });

        if let Some(book) = open_book {
            self.open_book(ctx, &book);
        } else if let Some(id) = remove_id {
            self.remove_book(id);
        }
    }
}

impl eframe::App for BookwormApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Kick off one non-blocking update check after the first frame paints.
        if !self.auto_update_started {
            self.auto_update_started = true;
            let ms = self.diag.finish_startup();
            self.startup_ms = Some(ms);
            self.trigger_update_check(ctx, false);
        }
        self.poll_update_events(ctx);

        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            self.import_paths(dropped);
        }

        self.render_update_banner(ctx);

        if self.active_reader.is_some() {
            self.render_reader_top_bar(ctx);
            self.render_reader_view(ctx);
        } else {
            self.render_library_top_bar(ctx);
            self.render_status_bar(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                self.render_library(ctx, ui);
            });
        }
    }
}
