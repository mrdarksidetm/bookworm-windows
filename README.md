# Bookworm Windows

A **pure Rust**, zero-WebView2, low-RAM eBook reader for Windows 11 built for older machines (~46 MB RAM, ~0.6s warm launch).

- **Publisher:** Abhijeet Yadav
- **Installer:** Raw Windows Installer (`.msi`, per-user, Start Menu shortcut, clean upgrade & uninstall)
- **Rendering:** `eframe` / `egui` with **OpenGL (`glow`)** — no WebView2, no Chromium, no Vulkan requirement
- **Storage:** Embedded SQLite (`rusqlite`, bundled) in `%APPDATA%\Bookworm\library.sqlite3`
- **Main:** [mrdarksidetm/bookworm-windows](https://github.com/mrdarksidetm/bookworm-windows) · **Backup:** [junksidetm/bookworm-windows](https://github.com/junksidetm/bookworm-windows)

## Features (`v0.3.0`)
- **EPUB** — Lazy chapter-by-chapter ZIP reading, real metadata extraction, Contents sidebar
- **PDF** — Native PDFium (`pdfium.dll` bundled inside MSI), single-page render, zoom controls (`-`/`+`)
- **CBZ** — Lazy single-page comic viewer (`PNG`/`JPEG`/`WebP`), natural numeric page sort, **Manga RTL** toggle
- **FB2** — FictionBook reader (title, author, sections, epigraphs, paragraphs)
- **Auto-Updater** — Non-blocking background check against GitHub Releases + one-click `.msi` in-place upgrade
- **Reading UX** — Light / Sepia / Dark themes, `A-`/`A+` font size, bookmarks (`Ctrl+B`), automatic progress save, keyboard shortcuts (`←`/`→`, `Esc`), drag-and-drop import, Explorer CLI open
