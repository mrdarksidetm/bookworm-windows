// Background GitHub Releases auto-updater using synchronous ureq (no Tokio bloat).

use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;

use serde::Deserialize;

const RELEASES_LATEST_API: &str =
    "https://api.github.com/repos/mrdarksidetm/bookworm-windows/releases/latest";
const USER_AGENT: &str = "Bookworm-Windows-Updater";

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub msi_name: String,
    pub download_url: String,
}

#[derive(Debug, Clone)]
pub enum UpdateEvent {
    UpToDate,
    Available(UpdateInfo),
    Progress { downloaded: u64, total: u64 },
    Downloaded(PathBuf),
    Error(String),
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

pub fn check_for_updates_async(
    current_version: &'static str,
    tx: Sender<UpdateEvent>,
    ctx: eframe::egui::Context,
) {
    thread::spawn(move || {
        let res = fetch_latest_update(current_version);
        let _ = tx.send(res);
        ctx.request_repaint();
    });
}

pub fn download_msi_async(
    info: UpdateInfo,
    tx: Sender<UpdateEvent>,
    ctx: eframe::egui::Context,
) {
    thread::spawn(move || {
        let res = download_msi(&info, &tx, &ctx);
        let _ = tx.send(res);
        ctx.request_repaint();
    });
}

fn fetch_latest_update(current_version: &str) -> UpdateEvent {
    let resp = ureq::get(RELEASES_LATEST_API)
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/vnd.github+json")
        .call();

    let release: GhRelease = match resp {
        Ok(r) => match r.into_json() {
            Ok(data) => data,
            Err(e) => return UpdateEvent::Error(format!("Update parse failed: {e}")),
        },
        Err(ureq::Error::Status(404, _)) => return UpdateEvent::UpToDate,
        Err(e) => return UpdateEvent::Error(format!("Update check failed: {e}")),
    };

    let remote_ver = release.tag_name.trim_start_matches('v').to_string();
    if !is_newer(current_version, &remote_ver) {
        return UpdateEvent::UpToDate;
    }

    let Some(asset) = release
        .assets
        .into_iter()
        .find(|a| a.name.to_ascii_lowercase().ends_with(".msi"))
    else {
        return UpdateEvent::Error("Latest release has no .msi installer".to_string());
    };

    // Sanitize filename to prevent path traversal.
    let safe_name = std::path::Path::new(&asset.name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Bookworm-Update.msi")
        .to_string();

    UpdateEvent::Available(UpdateInfo {
        version: remote_ver,
        msi_name: safe_name,
        download_url: asset.browser_download_url,
    })
}

fn download_msi(
    info: &UpdateInfo,
    tx: &Sender<UpdateEvent>,
    ctx: &eframe::egui::Context,
) -> UpdateEvent {
    use std::io::Read as _;

    if !info.download_url.starts_with("https://") {
        return UpdateEvent::Error("Refusing non-HTTPS update URL".to_string());
    }

    let resp = match ureq::get(&info.download_url)
        .set("User-Agent", USER_AGENT)
        .call()
    {
        Ok(r) => r,
        Err(e) => return UpdateEvent::Error(format!("Download failed: {e}")),
    };

    let total = resp
        .header("content-length")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let max_bytes: usize = 100 * 1024 * 1024;
    let mut reader = resp.into_reader();
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 64 * 1024];
    let mut last_report: u64 = 0;

    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if bytes.len() + n > max_bytes {
                    return UpdateEvent::Error("Update exceeds 100 MB safety limit".to_string());
                }
                bytes.extend_from_slice(&chunk[..n]);
                let downloaded = bytes.len() as u64;
                if downloaded - last_report >= 128 * 1024 || (total > 0 && downloaded >= total) {
                    last_report = downloaded;
                    let _ = tx.send(UpdateEvent::Progress { downloaded, total });
                    ctx.request_repaint();
                }
            }
            Err(e) => return UpdateEvent::Error(format!("Download read failed: {e}")),
        }
    }

    if bytes.len() < 100 * 1024 {
        return UpdateEvent::Error("Downloaded installer looks truncated".to_string());
    }

    let target = std::env::temp_dir().join(&info.msi_name);
    let mut file = match File::create(&target) {
        Ok(f) => f,
        Err(e) => return UpdateEvent::Error(format!("Cannot save installer: {e}")),
    };
    if let Err(e) = file.write_all(&bytes) {
        return UpdateEvent::Error(format!("Failed writing installer: {e}"));
    }

    UpdateEvent::Downloaded(target)
}

pub fn launch_msi_installer(path: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        // Write installer verbose log in the EXACT same folder as the .msi.
        // Bookworm deletes this log automatically after a clean startup.
        let log_path = path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("Bookworm-install.log");
        std::process::Command::new("msiexec")
            .arg("/i")
            .arg(path)
            .arg("/qb")
            .arg("/L*v")
            .arg(&log_path)
            .spawn()
            .map_err(|e| format!("Failed launching installer: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Err("MSI installation is only supported on Windows".to_string())
    }
}

pub fn is_newer(current: &str, candidate: &str) -> bool {
    let parse = |s: &str| -> (u32, u32, u32) {
        let mut it = s
            .trim_start_matches('v')
            .split('.')
            .map(|p| p.parse::<u32>().unwrap_or(0));
        (
            it.next().unwrap_or(0),
            it.next().unwrap_or(0),
            it.next().unwrap_or(0),
        )
    };
    parse(candidate) > parse(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_correctly() {
        assert!(is_newer("0.2.0", "0.3.0"));
        assert!(is_newer("0.3.0", "v0.3.1"));
        assert!(!is_newer("0.3.0", "0.3.0"));
        assert!(!is_newer("0.3.0", "0.2.9"));
    }
}
