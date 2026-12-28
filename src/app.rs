// Copyright 2026 Abhijeet Yadav (mrdarksidetm)

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui;

use crate::cbr::CbrBook;
use crate::cbz::CbzBook;
use crate::covers;
use crate::db::{AnnotationRecord, BookRecord, BookSort, BookmarkRecord, LibraryDb};
use crate::diag::{open_error_log, Diagnostics};
use crate::epub::{ChapterEntry, EpubBook};
use crate::fb2::Fb2Book;
use crate::mobi_reader;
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

    fn highlight_bg(self) -> egui::Color32 {
        match self {
            Self::Light => egui::Color32::from_rgb(255, 238, 153),
            Self::Sepia => egui::Color32::from_rgb(232, 204, 128),
            Self::Dark => egui::Color32::from_rgb(92, 76, 30),
        }
    }
}

enum ActiveSource {
    Epub(EpubBook),
    Fb2,
    Mobi,
    Pdf(PdfBook),
    Cbz(CbzBook),
    Cbr(CbrBook),
}

struct ActiveReader {
    book_id: i64,
    title: String,
    author: String,
    chapters: Vec<ChapterEntry>,
    chapter_index: usize,
    blocks: Vec<TextBlock>,
    page_texture: Option<egui::TextureHandle>,
    page_texture_2: Option<egui::TextureHandle>,
    pdf_zoom: f32,
    two_page: bool,
    manga_rtl: bool,
    bookmarks: Vec<BookmarkRecord>,
    notes: Vec<AnnotationRecord>,
    note_draft: String,
    show_find: bool,
    find_query: String,
    jump_input: String,
    source: ActiveSource,
    show_sidebar: bool,
    sidebar_tab: SidebarTab,
    scroll_to_top: bool,
}

impl ActiveReader {
    fn is_image_mode(&self) -> bool {
        matches!(
            self.source,
            ActiveSource::Pdf(_) | ActiveSource::Cbz(_) | ActiveSource::Cbr(_)
        )
    }

    fn is_pdf(&self) -> bool {
        matches!(self.source, ActiveSource::Pdf(_))
    }

    fn is_comic(&self) -> bool {
        matches!(self.source, ActiveSource::Cbz(_) | ActiveSource::Cbr(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SidebarTab {
    Contents,
    Bookmarks,
    Notes,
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
    cover_textures: HashMap<i64, Option<egui::TextureHandle>>,
    search: String,
    sort: BookSort,
    theme: ReaderTheme,
    font_size: f32,
    line_spacing: f32,
    column_width: f32,
    monospace: bool,
    auto_check_updates: bool,
    show_prefs: bool,
    editing_tags_for: Option<(i64, String)>,
    fullscreen: bool,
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
        let (
            db,
            books,
            theme,
            sort,
            font_size,
            line_spacing,
            column_width,
            monospace,
            auto_check_updates,
            status,
        ) = match LibraryDb::open_default() {
            Ok(db) => {
                diag.mark("db_opened");
                let theme = db
                    .get_pref("theme")
                    .map(|k| ReaderTheme::from_key(&k))
                    .unwrap_or(ReaderTheme::Dark);
                let sort = db
                    .get_pref("sort")
                    .map(|k| BookSort::from_key(&k))
                    .unwrap_or(BookSort::Recent);
                let font_size = db
                    .get_pref("font_size")
                    .and_then(|s| s.parse::<f32>().ok())
                    .map(|s| s.clamp(13.0, 30.0))
                    .unwrap_or(18.0);
                let line_spacing = db
                    .get_pref("line_spacing")
                    .and_then(|s| s.parse::<f32>().ok())
                    .map(|s| s.clamp(1.0, 2.0))
                    .unwrap_or(1.35);
                let column_width = db
                    .get_pref("column_width")
                    .and_then(|s| s.parse::<f32>().ok())
                    .map(|s| s.clamp(560.0, 960.0))
                    .unwrap_or(720.0);
                let monospace = db
                    .get_pref("monospace")
                    .map(|v| v == "1")
                    .unwrap_or(false);
                let auto_check_updates = db
                    .get_pref("auto_check_updates")
                    .map(|v| v != "0")
                    .unwrap_or(true);
                let books = db.search_books_sorted("", sort).unwrap_or_default();
                let count = books.len();
                (
                    Some(db),
                    books,
                    theme,
                    sort,
                    font_size,
                    line_spacing,
                    column_width,
                    monospace,
                    auto_check_updates,
                    format!("Library ready · {count} book(s)"),
                )
            }
            Err(err) => {
                let msg = format!("Database error: {err}");
                diag.record_error("db_open", &msg);
                (
                    None,
                    Vec::new(),
                    ReaderTheme::Dark,
                    BookSort::Recent,
                    18.0,
                    1.35,
                    720.0,
                    false,
                    true,
                    msg,
                )
            }
        };

        theme.apply(&cc.egui_ctx);
        let (update_tx, update_rx) = mpsc::channel();

        let mut app = Self {
            db,
            books,
            cover_textures: HashMap::new(),
            search: String::new(),
            sort,
            theme,
            font_size,
            line_spacing,
            column_width,
            monospace,
            auto_check_updates,
            show_prefs: false,
            editing_tags_for: None,
            fullscreen: false,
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

    fn save_pref(&self, key: &str, val: &str) {
        if let Some(db) = &self.db {
            let _ = db.set_pref(key, val);
        }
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
                            self.diag.record_error("updater_launch", &err);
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
            match db.search_books_sorted(&self.search, self.sort) {
                Ok(list) => self.books = list,
                Err(err) => self.status = format!("Search failed: {err}"),
            }
        }
    }

    fn cover_texture(&mut self, ctx: &egui::Context, book_id: i64) -> Option<egui::TextureId> {
        let entry = self.cover_textures.entry(book_id).or_insert_with(|| {
            let img = covers::load_cover_color_image(book_id)?;
            Some(ctx.load_texture(format!("cover_{book_id}"), img, egui::TextureOptions::LINEAR))
        });
        entry.as_ref().map(|t| t.id())
    }

    fn set_theme(&mut self, ctx: &egui::Context, theme: ReaderTheme) {
        self.theme = theme;
        theme.apply(ctx);
        self.save_pref("theme", theme.key());
    }

    fn set_font_size(&mut self, size: f32) {
        let clamped = size.clamp(13.0, 30.0);
        self.font_size = clamped;
        self.save_pref("font_size", &format!("{clamped:.0}"));
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
    }

    fn add_books_dialog(&mut self) {
        let files = rfd::FileDialog::new()
            .set_title("Add eBooks to Library")
            .add_filter(
                "Supported eBooks",
                &["epub", "pdf", "fb2", "cbz", "cbr", "mobi", "prc"],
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
                Ok(Some(id)) => {
                    added += 1;
                    self.cover_textures.remove(&id);
                }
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
            self.cover_textures.remove(&id);
            self.reload_books();
            if let Some(book) = self.books.iter().find(|b| b.id == id).cloned() {
                self.open_book(ctx, &book);
            }
        }
    }

    fn load_image_pages(
        ctx: &egui::Context,
        source: &mut ActiveSource,
        index: usize,
        total: usize,
        zoom: f32,
        two_page: bool,
    ) -> Result<(egui::TextureHandle, Option<egui::TextureHandle>), String> {
        let target_w = (1000.0 * zoom).round() as i32;
        let first_img = match source {
            ActiveSource::Pdf(pdf) => pdf.render_page(index, target_w)?,
            ActiveSource::Cbz(cbz) => cbz.render_page(index)?,
            ActiveSource::Cbr(cbr) => cbr.render_page(index)?,
            _ => return Err("Not an image book".to_string()),
        };
        let tex1 = ctx.load_texture("active_page_1", first_img, egui::TextureOptions::LINEAR);
        let tex2 = if two_page && index + 1 < total {
            let second_img = match source {
                ActiveSource::Pdf(pdf) => pdf.render_page(index + 1, (target_w / 2).max(400))?,
                ActiveSource::Cbz(cbz) => cbz.render_page(index + 1)?,
                ActiveSource::Cbr(cbr) => cbr.render_page(index + 1)?,
                _ => return Ok((tex1, None)),
            };
            Some(ctx.load_texture("active_page_2", second_img, egui::TextureOptions::LINEAR))
        } else {
            None
        };
        Ok((tex1, tex2))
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
        let notes = self
            .db
            .as_ref()
            .and_then(|db| db.list_notes(book.id).ok())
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
                        page_texture_2: None,
                        pdf_zoom: 1.0,
                        two_page: false,
                        manga_rtl: false,
                        bookmarks,
                        notes,
                        note_draft: String::new(),
                        show_find: false,
                        find_query: String::new(),
                        jump_input: String::new(),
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
                        page_texture_2: None,
                        pdf_zoom: 1.0,
                        two_page: false,
                        manga_rtl: false,
                        bookmarks,
                        notes,
                        note_draft: String::new(),
                        show_find: false,
                        find_query: String::new(),
                        jump_input: String::new(),
                        source: ActiveSource::Fb2,
                        show_sidebar: false,
                        sidebar_tab: SidebarTab::Contents,
                        scroll_to_top: true,
                    });
                    self.status = format!("Reading: {title}");
                }
                Err(err) => self.status = format!("Cannot open FB2: {err}"),
            },
            "mobi" | "prc" => match mobi_reader::open_mobi(path) {
                Ok(mobi) => {
                    let title = mobi.title.unwrap_or_else(|| book.title.clone());
                    let author = mobi.author.unwrap_or_else(|| book.author.clone());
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
                        blocks: mobi.blocks,
                        page_texture: None,
                        page_texture_2: None,
                        pdf_zoom: 1.0,
                        two_page: false,
                        manga_rtl: false,
                        bookmarks,
                        notes,
                        note_draft: String::new(),
                        show_find: false,
                        find_query: String::new(),
                        jump_input: String::new(),
                        source: ActiveSource::Mobi,
                        show_sidebar: false,
                        sidebar_tab: SidebarTab::Contents,
                        scroll_to_top: true,
                    });
                    self.status = format!("Reading MOBI: {title}");
                }
                Err(err) => self.status = format!("Cannot open MOBI: {err}"),
            },
            "pdf" => match PdfBook::open(path) {
                Ok(pdf) => {
                    let total = pdf.page_count();
                    let start_idx =
                        (book.current_page.max(0) as usize).min(total.saturating_sub(1));
                    let mut source = ActiveSource::Pdf(pdf);
                    let (tex1, tex2) =
                        match Self::load_image_pages(ctx, &mut source, start_idx, total, 1.0, false)
                        {
                            Ok(t) => t,
                            Err(err) => {
                                self.status = format!("PDF render failed: {err}");
                                return;
                            }
                        };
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
                        page_texture: Some(tex1),
                        page_texture_2: tex2,
                        pdf_zoom: 1.0,
                        two_page: false,
                        manga_rtl: false,
                        bookmarks,
                        notes,
                        note_draft: String::new(),
                        show_find: false,
                        find_query: String::new(),
                        jump_input: format!("{}", start_idx + 1),
                        source,
                        show_sidebar: false,
                        sidebar_tab: SidebarTab::Contents,
                        scroll_to_top: true,
                    });
                    self.status = format!("Reading PDF: {} ({}/{total})", book.title, start_idx + 1);
                }
                Err(err) => self.status = format!("Cannot open PDF: {err}"),
            },
            "cbz" => match CbzBook::open(path) {
                Ok(cbz) => {
                    let total = cbz.page_count();
                    let start_idx =
                        (book.current_page.max(0) as usize).min(total.saturating_sub(1));
                    let chapters = (0..total)
                        .map(|i| ChapterEntry {
                            title: cbz
                                .page_name(i)
                                .map(|n| format!("{} · {}", i + 1, n))
                                .unwrap_or_else(|| format!("Page {}", i + 1)),
                            zip_path: String::new(),
                        })
                        .collect();
                    let mut source = ActiveSource::Cbz(cbz);
                    let (tex1, tex2) =
                        match Self::load_image_pages(ctx, &mut source, start_idx, total, 1.0, false)
                        {
                            Ok(t) => t,
                            Err(err) => {
                                self.status = format!("CBZ render failed: {err}");
                                return;
                            }
                        };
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
                        page_texture: Some(tex1),
                        page_texture_2: tex2,
                        pdf_zoom: 1.0,
                        two_page: false,
                        manga_rtl: false,
                        bookmarks,
                        notes,
                        note_draft: String::new(),
                        show_find: false,
                        find_query: String::new(),
                        jump_input: format!("{}", start_idx + 1),
                        source,
                        show_sidebar: false,
                        sidebar_tab: SidebarTab::Contents,
                        scroll_to_top: true,
                    });
                    self.status = format!("Reading CBZ: {} ({}/{total})", book.title, start_idx + 1);
                }
                Err(err) => self.status = format!("Cannot open CBZ: {err}"),
            },
            "cbr" => match CbrBook::open(path) {
                Ok(cbr) => {
                    let total = cbr.page_count();
                    let start_idx =
                        (book.current_page.max(0) as usize).min(total.saturating_sub(1));
                    let chapters = (0..total)
                        .map(|i| ChapterEntry {
                            title: cbr
                                .page_name(i)
                                .map(|n| format!("{} · {}", i + 1, n))
                                .unwrap_or_else(|| format!("Page {}", i + 1)),
                            zip_path: String::new(),
                        })
                        .collect();
                    let mut source = ActiveSource::Cbr(cbr);
                    let (tex1, tex2) =
                        match Self::load_image_pages(ctx, &mut source, start_idx, total, 1.0, false)
                        {
                            Ok(t) => t,
                            Err(err) => {
                                self.status = format!("CBR render failed: {err}");
                                return;
                            }
                        };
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
                        page_texture: Some(tex1),
                        page_texture_2: tex2,
                        pdf_zoom: 1.0,
                        two_page: false,
                        manga_rtl: false,
                        bookmarks,
                        notes,
                        note_draft: String::new(),
                        show_find: false,
                        find_query: String::new(),
                        jump_input: format!("{}", start_idx + 1),
                        source,
                        show_sidebar: false,
                        sidebar_tab: SidebarTab::Contents,
                        scroll_to_top: true,
                    });
                    self.status = format!("Reading CBR: {} ({}/{total})", book.title, start_idx + 1);
                }
                Err(err) => self.status = err,
            },
            other => {
                self.status = format!("Unsupported format: {}", other.to_uppercase());
            }
        }
    }

    fn close_reader(&mut self) {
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
            ActiveSource::Fb2 | ActiveSource::Mobi => Ok(()),
            src => Self::load_image_pages(ctx, src, index, total, reader.pdf_zoom, reader.two_page)
                .map(|(t1, t2)| {
                    reader.page_texture = Some(t1);
                    reader.page_texture_2 = t2;
                }),
        };

        match result {
            Ok(()) => {
                reader.chapter_index = index;
                reader.jump_input = format!("{}", index + 1);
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

    fn rerender_active_image_page(&mut self, ctx: &egui::Context) {
        let Some(reader) = self.active_reader.as_mut() else {
            return;
        };
        if !reader.is_image_mode() {
            return;
        }
        let total = reader.chapters.len();
        match Self::load_image_pages(
            ctx,
            &mut reader.source,
            reader.chapter_index,
            total,
            reader.pdf_zoom,
            reader.two_page,
        ) {
            Ok((t1, t2)) => {
                reader.page_texture = Some(t1);
                reader.page_texture_2 = t2;
            }
            Err(err) => self.status = format!("Render failed: {err}"),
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
                    self.cover_textures.remove(&id);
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

    fn render_prefs_window(&mut self, ctx: &egui::Context) {
        if !self.show_prefs {
            return;
        }
        let mut open = self.show_prefs;
        let mut new_theme = None;
        let mut new_font_size = None;
        let mut new_line_spacing = None;
        let mut new_col_width = None;
        let mut new_mono = None;
        let mut new_auto_upd = None;

        egui::Window::new("Preferences")
            .open(&mut open)
            .resizable(false)
            .default_width(320.0)
            .show(ctx, |ui| {
                ui.strong("Theme");
                ui.horizontal(|ui| {
                    for t in [ReaderTheme::Light, ReaderTheme::Sepia, ReaderTheme::Dark] {
                        if ui.selectable_label(self.theme == t, t.label()).clicked() {
                            new_theme = Some(t);
                        }
                    }
                });
                ui.separator();

                let mut fs = self.font_size;
                if ui
                    .add(egui::Slider::new(&mut fs, 13.0..=30.0).text("Font size"))
                    .changed()
                {
                    new_font_size = Some(fs);
                }

                let mut ls = self.line_spacing;
                if ui
                    .add(egui::Slider::new(&mut ls, 1.0..=2.0).text("Line spacing"))
                    .changed()
                {
                    new_line_spacing = Some(ls);
                }

                let mut cw = self.column_width;
                if ui
                    .add(egui::Slider::new(&mut cw, 560.0..=960.0).text("Page width"))
                    .changed()
                {
                    new_col_width = Some(cw);
                }

                let mut mono = self.monospace;
                if ui.checkbox(&mut mono, "Use monospace font").changed() {
                    new_mono = Some(mono);
                }

                ui.separator();
                let mut auto_upd = self.auto_check_updates;
                if ui
                    .checkbox(&mut auto_upd, "Check for updates automatically")
                    .changed()
                {
                    new_auto_upd = Some(auto_upd);
                }
            });

        self.show_prefs = open;
        if let Some(t) = new_theme {
            self.set_theme(ctx, t);
        }
        if let Some(fs) = new_font_size {
            self.set_font_size(fs);
        }
        if let Some(ls) = new_line_spacing {
            self.line_spacing = ls;
            self.save_pref("line_spacing", &format!("{ls:.2}"));
        }
        if let Some(cw) = new_col_width {
            self.column_width = cw;
            self.save_pref("column_width", &format!("{cw:.0}"));
        }
        if let Some(m) = new_mono {
            self.monospace = m;
            self.save_pref("monospace", if m { "1" } else { "0" });
        }
        if let Some(a) = new_auto_upd {
            self.auto_check_updates = a;
            self.save_pref("auto_check_updates", if a { "1" } else { "0" });
        }
    }

    fn render_library_top_bar(&mut self, ctx: &egui::Context) {
        let mut check_updates = false;
        let mut sort_changed = false;
        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading("Bookworm");
                ui.separator();

                if ui.button("+ Add").clicked() {
                    self.add_books_dialog();
                }

                let search_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Search title, author, tag...")
                        .desired_width(210.0),
                );
                if search_resp.changed() {
                    self.reload_books();
                }

                egui::ComboBox::from_id_salt("sort_combo")
                    .selected_text(format!("Sort: {}", self.sort.label()))
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        for s in [
                            BookSort::Recent,
                            BookSort::Title,
                            BookSort::Author,
                            BookSort::Progress,
                        ] {
                            if ui.selectable_value(&mut self.sort, s, s.label()).changed() {
                                sort_changed = true;
                            }
                        }
                    });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Prefs").clicked() {
                        self.show_prefs = !self.show_prefs;
                    }
                    if ui.button("Updates").clicked() {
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
        if sort_changed {
            self.save_pref("sort", self.sort.key());
            self.reload_books();
        }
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
        let mut toggle_two_page = false;
        let mut toggle_find = false;
        let mut toggle_fs = false;

        let (title, pos, total, is_pdf, is_comic, rtl, two_page) = match &self.active_reader {
            Some(r) => (
                r.title.clone(),
                r.chapter_index + 1,
                r.chapters.len(),
                r.is_pdf(),
                r.is_comic(),
                r.manga_rtl,
                r.two_page,
            ),
            None => return,
        };

        egui::TopBottomPanel::top("reader_top_bar").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("← Library").clicked() {
                    go_back = true;
                }
                if ui.button("Panel").clicked() {
                    toggle_sidebar = true;
                }
                if ui.button("★").on_hover_text("Bookmark (Ctrl+B)").clicked() {
                    add_bm = true;
                }
                if !is_pdf && !is_comic && ui.button("Find").on_hover_text("Ctrl+F").clicked() {
                    toggle_find = true;
                }
                if ui
                    .selectable_label(two_page, "2-Page")
                    .on_hover_text("Toggle two-page spread")
                    .clicked()
                {
                    toggle_two_page = true;
                }
                ui.separator();
                ui.label(egui::RichText::new(title).strong());
                ui.label(
                    egui::RichText::new(format!("({pos}/{total})"))
                        .small()
                        .weak(),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("F11").on_hover_text("Fullscreen").clicked() {
                        toggle_fs = true;
                    }
                    if ui.button("Prefs").clicked() {
                        self.show_prefs = !self.show_prefs;
                    }
                    if is_pdf {
                        if ui.button("Zoom +").clicked() {
                            pdf_zoom_delta = 0.2;
                        }
                        if ui.button("Zoom -").clicked() {
                            pdf_zoom_delta = -0.2;
                        }
                    } else if is_comic {
                        let lbl = if rtl { "RTL" } else { "LTR" };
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

        if toggle_fs {
            self.toggle_fullscreen(ctx);
        }
        if let Some(sz) = new_font_size {
            self.set_font_size(sz);
        }
        if pdf_zoom_delta != 0.0 {
            if let Some(r) = self.active_reader.as_mut() {
                r.pdf_zoom = (r.pdf_zoom + pdf_zoom_delta).clamp(0.6, 2.2);
            }
            self.rerender_active_image_page(ctx);
        }
        if toggle_two_page {
            let need_rerender = if let Some(r) = self.active_reader.as_mut() {
                r.two_page = !r.two_page;
                r.is_image_mode()
            } else {
                false
            };
            if need_rerender {
                self.rerender_active_image_page(ctx);
            }
        }
        if toggle_find {
            if let Some(r) = self.active_reader.as_mut() {
                r.show_find = !r.show_find;
            }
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
                if self.diag.has_error_log && ui.small_button("⚠ Open Error Log").clicked() {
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
        let block_style = BlockStyle {
            theme: self.theme,
            font_size: self.font_size,
            line_spacing: self.line_spacing,
            monospace: self.monospace,
        };
        let (prev_key, next_key, esc_key, bm_key, find_key, f11_key) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::Escape),
                i.modifiers.ctrl && i.key_pressed(egui::Key::B),
                i.modifiers.ctrl && i.key_pressed(egui::Key::F),
                i.key_pressed(egui::Key::F11),
            )
        });

        if f11_key {
            self.toggle_fullscreen(ctx);
        }
        if esc_key {
            self.close_reader();
            return;
        }
        if bm_key {
            self.toggle_bookmark_current();
        }
        if find_key {
            if let Some(r) = self.active_reader.as_mut() {
                r.show_find = !r.show_find;
            }
        }

        let mut target_chapter: Option<usize> = None;
        let mut delete_bm_id: Option<i64> = None;
        let mut add_note_text: Option<(i64, usize, String)> = None;
        let mut delete_note_id: Option<i64> = None;

        if let Some(r) = &self.active_reader {
            let step = if r.is_image_mode() && r.two_page { 2 } else { 1 };
            let (step_back, step_fwd) = if r.manga_rtl {
                (next_key, prev_key)
            } else {
                (prev_key, next_key)
            };
            if step_back && r.chapter_index > 0 {
                target_chapter = Some(r.chapter_index.saturating_sub(step));
            } else if step_fwd && r.chapter_index + step < r.chapters.len() {
                target_chapter = Some(r.chapter_index + step);
            }
        }

        if let Some(reader) = self.active_reader.as_mut() {
            if reader.show_find && !reader.is_image_mode() {
                let find_lower = reader.find_query.trim().to_ascii_lowercase();
                let matches = if find_lower.is_empty() {
                    0
                } else {
                    reader
                        .blocks
                        .iter()
                        .filter(|b| match b {
                            TextBlock::Heading { text, .. }
                            | TextBlock::Paragraph(text)
                            | TextBlock::Quote(text)
                            | TextBlock::ListItem(text) => {
                                text.to_ascii_lowercase().contains(&find_lower)
                            }
                        })
                        .count()
                };
                egui::TopBottomPanel::top("find_bar").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Find:");
                        ui.add(
                            egui::TextEdit::singleline(&mut reader.find_query)
                                .hint_text("Search in current section...")
                                .desired_width(240.0),
                        );
                        if !find_lower.is_empty() {
                            ui.weak(format!("{matches} match(es)"));
                        }
                        if ui.small_button("×").clicked() {
                            reader.show_find = false;
                            reader.find_query.clear();
                        }
                    });
                });
            }

            if reader.show_sidebar {
                egui::SidePanel::left("reader_sidebar")
                    .default_width(260.0)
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
                                format!("★ ({})", reader.bookmarks.len()),
                            );
                            ui.selectable_value(
                                &mut reader.sidebar_tab,
                                SidebarTab::Notes,
                                format!("Notes ({})", reader.notes.len()),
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
                            SidebarTab::Notes => {
                                ui.add(
                                    egui::TextEdit::multiline(&mut reader.note_draft)
                                        .desired_rows(2)
                                        .hint_text("Write a note or quote..."),
                                );
                                if ui.button("Save Note").clicked()
                                    && !reader.note_draft.trim().is_empty()
                                {
                                    add_note_text = Some((
                                        reader.book_id,
                                        reader.chapter_index,
                                        std::mem::take(&mut reader.note_draft),
                                    ));
                                }
                                ui.separator();
                                if reader.notes.is_empty() {
                                    ui.weak("No notes yet.");
                                }
                                for n in &reader.notes {
                                    ui.group(|ui| {
                                        ui.label(&n.note);
                                        ui.horizontal(|ui| {
                                            if ui
                                                .small_button(format!("Section {}", n.chapter_index + 1))
                                                .clicked()
                                            {
                                                target_chapter =
                                                    Some(n.chapter_index.max(0) as usize);
                                            }
                                            if ui.small_button("Delete").clicked() {
                                                delete_note_id = Some(n.id);
                                            }
                                        });
                                    });
                                }
                            }
                        });
                    });
            }

            let cur_idx = reader.chapter_index;
            let total = reader.chapters.len();
            let step = if reader.is_image_mode() && reader.two_page { 2 } else { 1 };
            let is_image_mode = reader.is_image_mode();
            egui::TopBottomPanel::bottom("reader_nav_bar").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(cur_idx > 0, egui::Button::new("← Prev"))
                        .clicked()
                    {
                        target_chapter = Some(cur_idx.saturating_sub(step));
                    }
                    let progress = if total == 0 {
                        0.0
                    } else {
                        ((cur_idx + 1) as f32 / total as f32).clamp(0.0, 1.0)
                    };
                    let reserve = if is_image_mode { 195.0 } else { 95.0 };
                    ui.add(
                        egui::ProgressBar::new(progress)
                            .desired_width((ui.available_width() - reserve).max(80.0))
                            .text(format!("{} / {}", cur_idx + 1, total)),
                    );
                    if is_image_mode {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut reader.jump_input)
                                .desired_width(48.0),
                        );
                        if (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                            || ui.small_button("Go").clicked()
                        {
                            if let Ok(p) = reader.jump_input.trim().parse::<usize>() {
                                if p >= 1 && p <= total {
                                    target_chapter = Some(p - 1);
                                }
                            }
                        }
                    }
                    if ui
                        .add_enabled(cur_idx + step < total, egui::Button::new("Next →"))
                        .clicked()
                    {
                        target_chapter = Some(cur_idx + step);
                    }
                });
            });

            let text_color = self.theme.text_color();
            let font_size = self.font_size;
            let col_max = self.column_width;
            let scroll_top = std::mem::take(&mut reader.scroll_to_top);
            let two_page = reader.two_page;
            let is_pdf = reader.is_pdf();
            let manga_rtl = reader.manga_rtl;
            let find_lower = reader.find_query.trim().to_ascii_lowercase();
            let blocks_snapshot = if is_image_mode {
                Vec::new()
            } else {
                reader.blocks.clone()
            };
            let title_snap = reader.title.clone();
            let author_snap = reader.author.clone();
            let pdf_zoom = reader.pdf_zoom;
            let tex1_info = reader.page_texture.as_ref().map(|t| (t.id(), t.size_vec2()));
            let tex2_info = reader
                .page_texture_2
                .as_ref()
                .map(|t| (t.id(), t.size_vec2()));

            egui::CentralPanel::default().show(ctx, |ui| {
                let mut scroll = egui::ScrollArea::both().auto_shrink([false, false]);
                if scroll_top {
                    scroll = scroll.vertical_scroll_offset(0.0);
                }
                scroll.show(ui, |ui| {
                    if is_image_mode {
                        let avail_w = ui.available_width().max(240.0);
                        let avail_h = ui.available_height().max(200.0);
                        if two_page {
                            if let (Some((id1, s1)), Some((id2, s2))) = (tex1_info, tex2_info) {
                                let slot_w = (avail_w - 24.0) * 0.5;
                                let sc1 = (slot_w / s1.x).min(avail_h / s1.y);
                                let sc2 = (slot_w / s2.x).min(avail_h / s2.y);
                                let (left, right) = if manga_rtl {
                                    ((id2, s2 * sc2), (id1, s1 * sc1))
                                } else {
                                    ((id1, s1 * sc1), (id2, s2 * sc2))
                                };
                                ui.horizontal_centered(|ui| {
                                    ui.add_space(8.0);
                                    ui.image(left);
                                    ui.add_space(8.0);
                                    ui.image(right);
                                });
                            } else if let Some((id1, s1)) = tex1_info {
                                let sc = (avail_w / s1.x).min(avail_h / s1.y);
                                ui.vertical_centered(|ui| {
                                    ui.image((id1, s1 * sc));
                                });
                            }
                        } else if let Some((id1, s1)) = tex1_info {
                            let scale = if is_pdf {
                                (avail_w / s1.x).min(pdf_zoom.max(0.6))
                            } else {
                                (avail_w / s1.x).min(avail_h / s1.y)
                            };
                            ui.vertical_centered(|ui| {
                                ui.add_space(8.0);
                                ui.image((id1, s1 * scale));
                                ui.add_space(8.0);
                            });
                        }
                    } else if two_page && blocks_snapshot.len() >= 2 {
                        let mid = blocks_snapshot.len() / 2;
                        let col_w = ((ui.available_width() - 64.0) * 0.5).clamp(240.0, col_max);
                        ui.add_space(20.0);
                        ui.horizontal(|ui| {
                            ui.add_space(20.0);
                            ui.vertical(|ui| {
                                ui.set_width(col_w);
                                for b in &blocks_snapshot[..mid] {
                                    render_text_block(ui, b, &find_lower, &block_style);
                                }
                            });
                            ui.add_space(24.0);
                            ui.vertical(|ui| {
                                ui.set_width(col_w);
                                for b in &blocks_snapshot[mid..] {
                                    render_text_block(ui, b, &find_lower, &block_style);
                                }
                            });
                        });
                    } else {
                        let avail = ui.available_width();
                        let col_width = avail.min(col_max);
                        let side_pad = ((avail - col_width) * 0.5).max(16.0);
                        ui.add_space(24.0);
                        ui.horizontal(|ui| {
                            ui.add_space(side_pad);
                            ui.allocate_ui(egui::vec2(col_width, ui.available_height()), |ui| {
                                if cur_idx == 0 {
                                    ui.label(
                                        egui::RichText::new(&title_snap)
                                            .size(font_size + 10.0)
                                            .strong()
                                            .color(text_color),
                                    );
                                    ui.label(
                                        egui::RichText::new(&author_snap)
                                            .size(font_size - 2.0)
                                            .weak(),
                                    );
                                    ui.add_space(16.0);
                                    ui.separator();
                                    ui.add_space(16.0);
                                }
                                for b in &blocks_snapshot {
                                    render_text_block(ui, b, &find_lower, &block_style);
                                }
                                ui.add_space(48.0);
                            });
                        });
                    }
                });
            });
        }

        if let Some((book_id, ch_idx, note_txt)) = add_note_text {
            if let (Some(db), Some(reader)) = (&self.db, self.active_reader.as_mut()) {
                let _ = db.add_note(book_id, ch_idx, &note_txt);
                if let Ok(list) = db.list_notes(book_id) {
                    reader.notes = list;
                }
            }
        }
        if let Some(note_id) = delete_note_id {
            if let (Some(db), Some(reader)) = (&self.db, self.active_reader.as_mut()) {
                let _ = db.delete_note(note_id);
                if let Ok(list) = db.list_notes(reader.book_id) {
                    reader.notes = list;
                }
            }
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
                ui.label("Drop EPUB, PDF, FB2, MOBI, CBZ, or CBR files here, or click \"+ Add\".");
                ui.add_space(16.0);
                if ui.button("+ Add Your First Book").clicked() {
                    self.add_books_dialog();
                }
            });
            return;
        }

        let mut open_book: Option<BookRecord> = None;
        let mut remove_id: Option<i64> = None;
        let mut start_edit_tags: Option<(i64, String)> = None;
        let mut save_tags: Option<(i64, String)> = None;

        let books_snapshot = self.books.clone();
        let cover_ids: HashMap<i64, Option<egui::TextureId>> = books_snapshot
            .iter()
            .map(|b| (b.id, self.cover_texture(ctx, b.id)))
            .collect();

        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.list_view {
                for book in &books_snapshot {
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            if let Some(Some(tid)) = cover_ids.get(&book.id) {
                                ui.image((*tid, egui::vec2(38.0, 54.0)));
                            }
                            ui.vertical(|ui| {
                                ui.strong(&book.title).on_hover_text(&book.path);
                                let tag_part = if book.tags.is_empty() {
                                    String::new()
                                } else {
                                    format!(" · #{}", book.tags)
                                };
                                ui.label(
                                    egui::RichText::new(if book.total_pages > 0 {
                                        format!(
                                            "{} · {} · {}/{} ({}%){}",
                                            book.author,
                                            book.format.to_uppercase(),
                                            (book.current_page + 1).min(book.total_pages),
                                            book.total_pages,
                                            book.progress_percent,
                                            tag_part
                                        )
                                    } else {
                                        format!(
                                            "{} · {} · {}%{}",
                                            book.author,
                                            book.format.to_uppercase(),
                                            book.progress_percent,
                                            tag_part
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
                                    if ui.small_button("Tags").clicked() {
                                        start_edit_tags = Some((book.id, book.tags.clone()));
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
                    for book in &books_snapshot {
                        ui.allocate_ui(egui::vec2(190.0, 290.0), |ui| {
                            ui.group(|ui| {
                                ui.set_min_size(egui::vec2(174.0, 274.0));
                                ui.vertical_centered(|ui| {
                                    if let Some(Some(tid)) = cover_ids.get(&book.id) {
                                        ui.image((*tid, egui::vec2(106.0, 146.0)));
                                    } else {
                                        ui.add_space(56.0);
                                        ui.label(
                                            egui::RichText::new(book.format.to_uppercase())
                                                .size(20.0)
                                                .strong(),
                                        );
                                        ui.add_space(56.0);
                                    }
                                    ui.add_space(6.0);
                                    ui.label(egui::RichText::new(&book.title).strong())
                                        .on_hover_text(&book.path);
                                    ui.label(egui::RichText::new(&book.author).small().weak());
                                    if !book.tags.is_empty() {
                                        ui.label(
                                            egui::RichText::new(format!("#{}", book.tags))
                                                .small()
                                                .weak(),
                                        );
                                    }
                                    ui.add_space(4.0);
                                    let progress =
                                        (book.progress_percent as f32 / 100.0).clamp(0.0, 1.0);
                                    ui.add(egui::ProgressBar::new(progress).show_percentage());
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        if ui.small_button("Read").clicked() {
                                            open_book = Some(book.clone());
                                        }
                                        if ui.small_button("Tags").clicked() {
                                            start_edit_tags = Some((book.id, book.tags.clone()));
                                        }
                                        if ui.small_button("×").clicked() {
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

        if let Some((bid, mut draft)) = self.editing_tags_for.take() {
            let mut keep_open = true;
            egui::Window::new("Edit Tags")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Comma-separated tags:");
                    ui.add(
                        egui::TextEdit::singleline(&mut draft)
                            .hint_text("e.g. sci-fi, favorite")
                            .desired_width(220.0),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() {
                            save_tags = Some((bid, draft.clone()));
                            keep_open = false;
                        }
                        if ui.button("Cancel").clicked() {
                            keep_open = false;
                        }
                    });
                });
            if keep_open {
                self.editing_tags_for = Some((bid, draft));
            }
        }

        if let Some((bid, tags)) = save_tags {
            if let Some(db) = &self.db {
                let _ = db.update_tags(bid, &tags);
            }
            self.reload_books();
        } else if let Some(pair) = start_edit_tags {
            self.editing_tags_for = Some(pair);
        }

        if let Some(book) = open_book {
            self.open_book(ctx, &book);
        } else if let Some(id) = remove_id {
            self.remove_book(id);
        }
    }
}

struct BlockStyle {
    theme: ReaderTheme,
    font_size: f32,
    line_spacing: f32,
    monospace: bool,
}

fn render_text_block(
    ui: &mut egui::Ui,
    block: &TextBlock,
    find_lower: &str,
    style: &BlockStyle,
) {
    let text_color = style.theme.text_color();
    let highlight_bg = style.theme.highlight_bg();
    let font_size = style.font_size;
    let line_extra = (font_size * (style.line_spacing - 1.0)).max(2.0);
    let family = if style.monospace {
        egui::FontFamily::Monospace
    } else {
        egui::FontFamily::Proportional
    };

    let make_rt = |txt: &str, size: f32, strong: bool, italic: bool| {
        let mut rt = egui::RichText::new(txt)
            .font(egui::FontId::new(size, family.clone()))
            .color(text_color);
        if strong {
            rt = rt.strong();
        }
        if italic {
            rt = rt.italics();
        }
        if !find_lower.is_empty() && txt.to_ascii_lowercase().contains(find_lower) {
            rt = rt.background_color(highlight_bg);
        }
        rt
    };

    match block {
        TextBlock::Heading { level, text } => {
            let boost = match level {
                1 => 9.0,
                2 => 6.0,
                3 => 3.5,
                _ => 2.0,
            };
            ui.add_space(12.0);
            ui.label(make_rt(text, font_size + boost, true, false));
            ui.add_space(6.0 + line_extra * 0.5);
        }
        TextBlock::Paragraph(text) => {
            ui.label(make_rt(text, font_size, false, false));
            ui.add_space(8.0 + line_extra);
        }
        TextBlock::Quote(text) => {
            ui.indent("quote", |ui| {
                ui.label(make_rt(text, font_size - 1.0, false, true));
            });
            ui.add_space(6.0 + line_extra);
        }
        TextBlock::ListItem(text) => {
            ui.indent("list_item", |ui| {
                ui.label(make_rt(&format!("• {text}"), font_size, false, false));
            });
            ui.add_space(3.0 + line_extra * 0.5);
        }
    }
}

impl eframe::App for BookwormApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.auto_update_started {
            self.auto_update_started = true;
            let ms = self.diag.finish_startup();
            self.startup_ms = Some(ms);
            if self.auto_check_updates {
                self.trigger_update_check(ctx, false);
            }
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
        self.render_prefs_window(ctx);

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
