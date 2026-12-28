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


---
### [CI Verification & Release: Bookworm Windows v0.3.0] - 2026-12-29 00:50:00 IST
- **Status:** Completed & Published Live on Both Accounts (`v0.3.0`, Raw `.msi` Direct Download)
- **Commit:** `3d5592d`
- **Workflow Runs:**
  - `mrdarksidetm/bookworm-windows`: [Run #52365491332](https://github.com/mrdarksidetm/bookworm-windows/actions/runs/52365491332) (`success`)
  - `junksidetm/bookworm-windows`: [Run #52365489703](https://github.com/junksidetm/bookworm-windows/actions/runs/52365489703) (`success`)
- **Releases (exact tag title `v0.3.0`, raw `.msi` asset):**
  - Main: [https://github.com/mrdarksidetm/bookworm-windows/releases/tag/v0.3.0](https://github.com/mrdarksidetm/bookworm-windows/releases/tag/v0.3.0)
  - Backup: [https://github.com/junksidetm/bookworm-windows/releases/tag/v0.3.0](https://github.com/junksidetm/bookworm-windows/releases/tag/v0.3.0)
- **Artifact Metrics:**
  - `bookworm.exe`: **`5.93 MB`** · `pdfium.dll` (non-V8, `chromium/8230`): **`7.51 MB`**
  - `Bookworm-Windows-v0.3.0.msi`: **`6,242,304` bytes (`5.95 MB`)**
  - SHA-256: `bda47db89dc3261e0cd8f4f0c47a041e8e4e63c0b7a0bb558d6efa39cd45aace`
- **Checks Passed:** `cargo test` (all passing), `cargo clippy --all-targets -- -D warnings` (zero warnings), WiX v5 per-user `.msi` (`Manufacturer="Abhijeet Yadav"`).


---
### [v0.4.0 - Full Installer Wizard (User/Admin Choice, Folder, Progress & Launch) + Updater Progress Bar] - 2026-12-29 01:00:00 IST
- **Status:** Implemented & Pushing to Windows CI on Both Accounts
- **Installer UX (`wix/Package.wxs` + `WixToolset.UI.wixext`):**
  - Switched from silent minimal `.msi` to full **`WixUI_Advanced`** wizard with `Scope="perUserOrMachine"`:
    - Choose **"Just for me" (no Admin)** vs **"Everyone on this computer" (Admin)**.
    - Choose install folder (`APPLICATIONFOLDER`).
    - Full Windows Installer progress bar & status text.
    - Finish dialog with checked **"Launch Bookworm"** checkbox.
- **In-App Auto-Updater (`src/updater.rs`, `src/app.rs`):**
  - Added streaming download progress events (`UpdateEvent::Progress { downloaded, total }`) rendered as a live `egui::ProgressBar` (`MB / MB` + `%`).
- **CI Optimization:** Added `paths-ignore: ['Version.md', 'README.md']` so doc-only pushes never trigger redundant Windows builds.


---
### [v0.4.1 - Same-Folder Error & Startup Timing Collector + Auto-Deleting Logs] - 2026-12-29 01:02:00 IST
- **Status:** Implemented & Pushing to Windows CI on Both Accounts
- **Same-Folder Logging (`wix/Package.wxs`, `src/diag.rs`, `src/updater.rs`):**
  - Installer records `[SourceDir]` to `HKCU\Software\Abhijeet Yadav\Bookworm\LastMsiDir` and sets `MsiLogging=voicewarmupx`.
  - Auto-updater runs `msiexec /i "<msi>" /qb /L*v "<msi_dir>\Bookworm-install.log"`.
  - `src/diag.rs` measures exact startup stages (`process_start`, `before_eframe_run`, `eframe_context_ready`, `db_opened`, `first_frame`), installs a panic hook, and writes `<msi_dir>\Bookworm-error.log` **only** if an error/panic occurs or startup takes `>= 3000 ms`.
  - On a clean, healthy launch, both `Bookworm-error.log` and `Bookworm-install.log` are **automatically deleted**.
- **UI (`src/app.rs`):** Displays exact `Startup: XXX ms` in the status bar and a clickable `⚠ Open Error Log` button whenever a saved error log exists.
