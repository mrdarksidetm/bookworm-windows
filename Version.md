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


---
### [CI Verification & Release: Bookworm Windows v0.4.1] - 2026-12-29 01:09:00 IST
- **Status:** Completed & Published Live on Both Accounts (`v0.4.1`, Raw `.msi` Direct Download)
- **Commit:** `0eb8098`
- **Workflow Runs:**
  - `mrdarksidetm/bookworm-windows`: [Run #52369731887](https://github.com/mrdarksidetm/bookworm-windows/actions/runs/52369731887) (`success`, `2m 10s`)
  - `junksidetm/bookworm-windows`: [Run #52369728310](https://github.com/junksidetm/bookworm-windows/actions/runs/52369728310) (`success`, `2m 27s`)
- **Releases (exact tag title `v0.4.1`, raw `.msi` asset):**
  - Main: [https://github.com/mrdarksidetm/bookworm-windows/releases/tag/v0.4.1](https://github.com/mrdarksidetm/bookworm-windows/releases/tag/v0.4.1)
  - Backup: [https://github.com/junksidetm/bookworm-windows/releases/tag/v0.4.1](https://github.com/junksidetm/bookworm-windows/releases/tag/v0.4.1)
- **Artifact:** `Bookworm-Windows-v0.4.1.msi` (`6,541,312` bytes / **6.24 MB**)
- **SHA-256:** `3ee595891adfce11ed90b597b8ff2647d0e93172878dad814a48839fd35215d9`
- **Verified Features:** `WixUI_Advanced` full wizard (`Just for me` vs `Everyone / Admin`, install folder, full progress bar, checked `Launch Bookworm` checkbox), `MsiLogging=voicewarmupx`, `LastMsiDir` same-folder logging, `src/diag.rs` startup timing & error collector with auto-delete on clean launch, live updater download progress bar.


---
### [v0.5.0 - Critical Lag Fix (Zero Per-Frame reg.exe!) + Official Bookworm .ico Icon] - 2026-12-29 01:18:00 IST
- **Status:** Implemented & Pushing to Windows CI on Both Accounts
- **Critical Performance Fix (`src/diag.rs`, `src/app.rs`):**
  - **Root cause of severe lag in `v0.4.1`:** `render_status_bar()` called `has_saved_error_log()` on every frame (~60 FPS), which called `log_dir()` → spawned **`reg.exe query`** + `fs::create_dir_all()` **60 times per second**!
  - Cached `log_dir()` once via `OnceLock<PathBuf>` and cached `diag.has_error_log: bool` on `BookwormApp` — **zero subprocess spawns and zero filesystem calls per frame**.
  - Added OpenGL renderer detection (`glow::RENDERER`) logged in `Bookworm-error.log` if software fallback (`GDI Generic`/`llvmpipe`/`swiftshader`) is ever detected.
- **Official Bookworm Linux Icon (`assets/bookworm.svg`, `scripts/make_icons.py`, `build.rs`, `wix/Package.wxs`):**
  - Downloaded official `babluboy/bookworm` 256px vector logo SVG.
  - CI renders crisp multi-size `assets/bookworm.ico` (`16, 24, 32, 48, 64, 128, 256` px) + `assets/bookworm-64.png` via `resvg-py` + `Pillow`.
  - Embedded into `bookworm.exe` (`winresource`), runtime window/taskbar (`ViewportBuilder::with_icon`), Start Menu shortcut, and Add/Remove Programs (`ARPPRODUCTICON`).


---
### [CI Verification & Release: Bookworm Windows v0.5.0] - 2026-12-29 01:22:00 IST
- **Status:** Completed & Published Live on Both Accounts (`v0.5.0`, Raw `.msi` Direct Download)
- **Commit:** `41ae361`
- **Workflow Runs:**
  - `mrdarksidetm/bookworm-windows`: [Run #52372103550](https://github.com/mrdarksidetm/bookworm-windows/actions/runs/52372103550) (`success`, `2m 40s`)
  - `junksidetm/bookworm-windows`: [Run #52372099542](https://github.com/junksidetm/bookworm-windows/actions/runs/52372099542) (`success`, `2m 26s`)
- **Releases (exact tag title `v0.5.0`, raw `.msi` asset):**
  - Main: [https://github.com/mrdarksidetm/bookworm-windows/releases/tag/v0.5.0](https://github.com/mrdarksidetm/bookworm-windows/releases/tag/v0.5.0)
  - Backup: [https://github.com/junksidetm/bookworm-windows/releases/tag/v0.5.0](https://github.com/junksidetm/bookworm-windows/releases/tag/v0.5.0)
- **Artifact:** `Bookworm-Windows-v0.5.0.msi` (`6,590,464` bytes / **6.29 MB**)
- **SHA-256:** `b2088bb2003927a3518028115ff4b3d1fb265381424e7c65950a0a99b19af38b`
- **Verified Fixes:** Eliminated 60×/sec `reg.exe` subprocess spawn in `render_status_bar()` (`OnceLock` + cached `has_error_log`), added software OpenGL detection (`glow::RENDERER`), and embedded official Bookworm Linux SVG logo as multi-size `bookworm.ico` (`16..256` px) + `bookworm-64.png`.


---
### [v0.6.0 - Full Bookworm Feature Parity Batch + Installer Artwork & File Associations] - 2026-12-29 01:33:00 IST
- **Status:** Implemented & Pushing to Windows CI on Both Accounts
- **Installer Visuals & File Associations (`scripts/make_icons.py`, `wix/Package.wxs`):**
  - Added custom `WixUIBannerBmp` (`493×58`) and `WixUIDialogBmp` (`493×312`) BMP wizard artwork featuring the official Bookworm Linux logo.
  - Added Windows `ProgId` + `Extension` file associations (`.epub`, `.pdf`, `.fb2`, `.cbz`, `.mobi`, `.prc`) with Bookworm icon and `"Open with Bookworm"` verb.
- **New Formats & Readers:**
  - `src/mobi_reader.rs`: Pure Rust MOBI/PRC reader (`mobi 0.8`).
  - `src/cbr.rs`: Lazy CBR reader using system `7z.exe` / `unrar.exe` with automatic temp cleanup on `Drop`.
  - `src/covers.rs`: Compact `<= 200px` PNG cover thumbnail extraction/caching for EPUB, PDF, and CBZ.
- **Reader & Library Upgrades (`src/app.rs`, `src/db.rs`):**
  - **Two-Page Spread (`2-Page`)** for EPUB/FB2/MOBI (two-column text), PDF, and CBZ/CBR (respects Manga RTL).
  - **Search inside book (`Ctrl+F`)** with live match count & highlight + **Jump to Page** input for PDF/CBZ/CBR.
  - **Notes / Annotations** sidebar tab (`annotations` table in SQLite) with add/delete & section jump.
  - **Tags** per book (`books.tags` migration, editable modal, searchable from Library).
  - **Sort menu** (`Recent`, `Title`, `Author`, `Progress`) persisted in SQLite.
  - **Preferences panel** (Theme, Font size, Line spacing, Page width, Monospace toggle, Auto-update toggle).
  - **`F11` Fullscreen** distraction-free mode.
- **Still Deferred (honest scope):** Inline embedded images inside EPUB chapters and multi-language UI translations.


---
### [CI Verification & Release: Bookworm Windows v0.6.0] - 2026-12-29 01:44:00 IST
- **Status:** Completed & Published Live on Both Accounts (`v0.6.0`, Raw `.msi` Direct Download)
- **Commit:** `348b304`
- **Workflow Runs:**
  - `mrdarksidetm/bookworm-windows`: [Run #52376010479](https://github.com/mrdarksidetm/bookworm-windows/actions/runs/52376010479) (`success`, `2m 32s`)
  - `junksidetm/bookworm-windows`: [Run #52376006888](https://github.com/junksidetm/bookworm-windows/actions/runs/52376006888) (`success`)
- **Releases (exact tag title `v0.6.0`, raw `.msi` asset):**
  - Main: [https://github.com/mrdarksidetm/bookworm-windows/releases/tag/v0.6.0](https://github.com/mrdarksidetm/bookworm-windows/releases/tag/v0.6.0)
  - Backup: [https://github.com/junksidetm/bookworm-windows/releases/tag/v0.6.0](https://github.com/junksidetm/bookworm-windows/releases/tag/v0.6.0)
- **Artifact:** `Bookworm-Windows-v0.6.0.msi` (`7,196,672` bytes / **6.86 MB**)
- **SHA-256:** `5f68fec8e2d0eb3b5b840963e0ff89d6d031c7b741cd4269ca16f290629532a5`
- **Verified Features:** Official Bookworm Linux icon on installer banner (`493×58`), welcome/finish dialog (`493×312`), `bookworm.exe`, taskbar, Start Menu, Add/Remove Programs & file types; ProgId associations (`.epub`, `.pdf`, `.fb2`, `.cbz`, `.mobi`, `.prc`); covers, MOBI/PRC, CBR (7-Zip/UnRAR), 2-page spread, `Ctrl+F` search, Jump to Page, Notes/Annotations, Tags, Sort menu, Preferences panel, `F11` fullscreen.


---
### [Planned Roadmap / Remaining Items] - 2026-12-29 01:52:00 IST
- **Status:** Planned (Deferred from `v0.6.0` for future release)
- **Remaining Upstream Parity Items:**
  - **Inline embedded images inside EPUB chapters:** Render `<img>` elements from EPUB ZIP manifest lazily alongside `TextBlock` items inside the reading column.
  - **Multi-language UI translations (i18n):** Externalize UI strings into lightweight localization tables (`en` default + optional community locales).
  - **Optional polish:** Single-instance lock when double-clicking a second book from Explorer; custom folder watcher / recursive directory scan; in-app error log summary viewer.
