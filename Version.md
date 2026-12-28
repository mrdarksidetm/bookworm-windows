# Version & Changelog History

## Project: Bookworm Windows
**Repository (Main):** [mrdarksidetm/bookworm-windows](https://github.com/mrdarksidetm/bookworm-windows)
**Repository (Backup):** [junksidetm/bookworm-windows](https://github.com/junksidetm/bookworm-windows)
**Publisher:** Abhijeet Yadav
**Architecture:** Pure Rust (`eframe`/`egui` OpenGL `glow`, bundled SQLite, PDFium, zero WebView2)

---

### [v0.2.0 - Graduated from testing-ground] - 2026-12-29 00:19:00 IST
- **Status:** Completed & Verified Live on Windows 11 (Intel i3-4010U / 3.93 GB RAM)
- **Benchmarks Measured:**
  - `bookworm.exe`: `4.06 MB` · `Bookworm-Windows-v0.2.0.msi`: `1.99 MB`
  - Warm launch to visible window: **`606 ms`** at **`46.3 MB` RAM** (zero WebView2 / Chromium overhead)
  - Verified Uninstall Registry: `Publisher: Abhijeet Yadav`, `DisplayVersion: 0.2.0.0`
- **Features Included:** Lazy EPUB & FB2 readers, SQLite library, bookmarks (`Ctrl+B`), progress tracking, Light/Sepia/Dark themes, font size controls, drag-and-drop import, per-user WiX v5 `.msi` installer.

---

### [v0.3.0 - Standalone Graduation, PDF/CBZ Readers & In-App Auto-Updater] - 2026-12-29 00:35:00 IST
- **Status:** Implemented & Pushing to Windows CI on Both Accounts
- **New Features:**
  - `src/pdf.rs`: PDF reader backed by `pdfium-render 0.8` + CI-bundled non-V8 `pdfium.dll` (`chromium/8230`, 4.17 MB compressed), lazy `OnceLock` initialization, single-page render with immediate texture eviction, zoom controls.
  - `src/cbz.rs`: Lazy CBZ comic archive reader (`zip 2.2` + `image 0.25` PNG/JPEG/WebP only), natural numeric page sort, Manga RTL toggle.
  - `src/updater.rs`: Zero-Tokio background auto-updater (`ureq 2.12` rustls + `serde`) checking `mrdarksidetm/bookworm-windows/releases/latest` after first frame paints, showing an in-app update banner, downloading raw `.msi`, and upgrading via `msiexec /i ... /qb`.
  - `src/main.rs`: Explicit `.with_visible(true)`, `.with_active(true)`, `.with_minimized(false)` to prevent spawning minimized.
  - `wix/Package.wxs`: Bundles `bookworm.exe` and `pdfium.dll` with `Manufacturer="Abhijeet Yadav"`.
- **CI/CD:** `.github/workflows/build-windows.yml` downloads `pdfium-win-x64.tgz`, runs `cargo test`, `cargo clippy --all-targets -- -D warnings`, builds release binary & WiX v5 `.msi`, and publishes raw `.msi` GitHub Releases on `v*` tags.
