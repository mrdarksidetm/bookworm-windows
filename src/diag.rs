// Startup timing & error collector.
// Caches the resolved log directory ONCE so rendering never spawns reg.exe or
// hits the filesystem on every frame (critical for low-power CPUs).
// Writes logs in the same folder the .msi was launched from (stored in
// HKCU\Software\Abhijeet Yadav\Bookworm\LastMsiDir during install), falling
// back to %APPDATA%\Bookworm when unavailable.
// On a clean launch (no errors and startup < 3000 ms), stale log files are
// deleted automatically.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const SLOW_STARTUP_MS: u128 = 3000;

static CACHED_LOG_DIR: OnceLock<PathBuf> = OnceLock::new();

pub struct Diagnostics {
    started: Instant,
    steps: Vec<(String, u128)>,
    errors: Vec<String>,
    gl_renderer: Option<String>,
    finalized: bool,
    pub has_error_log: bool,
}

impl Diagnostics {
    pub fn start() -> Self {
        let mut d = Self {
            started: Instant::now(),
            steps: Vec::new(),
            errors: Vec::new(),
            gl_renderer: None,
            finalized: false,
            has_error_log: false,
        };
        d.mark("process_start");
        d
    }

    pub fn install_panic_hook() {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let msg = format!("PANIC: {info}");
            let _ = append_line(&error_log_path(), &msg);
            prev(info);
        }));
    }

    pub fn mark(&mut self, stage: &str) {
        let ms = self.started.elapsed().as_millis();
        self.steps.push((stage.to_string(), ms));
    }

    pub fn set_gl_renderer(&mut self, renderer: String) {
        self.gl_renderer = Some(renderer);
    }

    pub fn record_error(&mut self, context: &str, err: &str) {
        let ms = self.started.elapsed().as_millis();
        let line = format!("[+{ms}ms] ERROR ({context}): {err}");
        self.errors.push(line.clone());
        let _ = append_line(&error_log_path(), &line);
        self.has_error_log = true;
    }

    pub fn total_ms(&self) -> u128 {
        self.started.elapsed().as_millis()
    }

    pub fn finish_startup(&mut self) -> u128 {
        if self.finalized {
            return self.total_ms();
        }
        self.finalized = true;
        self.mark("first_frame");
        let total = self.total_ms();

        let sw_gl = self
            .gl_renderer
            .as_deref()
            .map(|r| r.to_ascii_lowercase())
            .is_some_and(|r| r.contains("gdi generic") || r.contains("llvmpipe") || r.contains("swiftshader"));

        if !self.errors.is_empty() || total >= SLOW_STARTUP_MS || sw_gl {
            let mut report = String::new();
            report.push_str(&format!(
                "=== Bookworm Startup Report ({total} ms, slow={}, sw_gl={sw_gl}) ===\n",
                total >= SLOW_STARTUP_MS
            ));
            if let Some(r) = &self.gl_renderer {
                report.push_str(&format!("  GL renderer: {r}\n"));
            }
            for (stage, ms) in &self.steps {
                report.push_str(&format!("  +{ms:>6} ms  {stage}\n"));
            }
            for err in &self.errors {
                report.push_str(&format!("  {err}\n"));
            }
            let _ = append_line(&error_log_path(), report.trim_end());
            self.has_error_log = true;
        } else {
            cleanup_clean_logs();
            self.has_error_log = false;
        }

        total
    }
}

/// Cached folder where the `.msi` was originally run from (resolved ONCE).
pub fn log_dir() -> &'static Path {
    CACHED_LOG_DIR.get_or_init(|| {
        #[cfg(target_os = "windows")]
        if let Some(dir) = read_last_msi_dir_registry() {
            let p = PathBuf::from(dir);
            if p.is_dir() {
                return p;
            }
        }
        fallback_data_dir()
    })
}

pub fn error_log_path() -> PathBuf {
    let base = log_dir();
    let _ = fs::create_dir_all(base);
    base.join("Bookworm-error.log")
}

pub fn install_log_path() -> PathBuf {
    log_dir().join("Bookworm-install.log")
}

pub fn cleanup_clean_logs() {
    for p in [error_log_path(), install_log_path()] {
        if p.is_file() {
            let _ = fs::remove_file(p);
        }
    }
}

pub fn open_error_log() {
    let path = error_log_path();
    #[cfg(target_os = "windows")]
    if path.is_file() {
        let _ = std::process::Command::new("notepad.exe").arg(path).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    let _ = path;
}

#[cfg(target_os = "windows")]
fn read_last_msi_dir_registry() -> Option<String> {
    let out = std::process::Command::new("reg.exe")
        .args([
            "query",
            r"HKCU\Software\Abhijeet Yadav\Bookworm",
            "/v",
            "LastMsiDir",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if let Some(pos) = line.find("REG_SZ") {
            let val = line[pos + "REG_SZ".len()..].trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn append_line(path: &Path, text: &str) -> std::io::Result<()> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(f, "[{ts}] {text}")
}

fn fallback_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("Bookworm");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local/share/bookworm");
    }
    PathBuf::from(".")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_startup_stages_monotonically() {
        let mut d = Diagnostics::start();
        d.mark("db_opened");
        d.mark("ui_ready");
        assert!(d.steps.len() >= 3);
        assert!(d.steps[1].1 <= d.steps[2].1);
    }
}
