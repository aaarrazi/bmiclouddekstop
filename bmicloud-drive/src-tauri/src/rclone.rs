use crate::config::{app_data_root, AppConfig, DEFAULT_RC_PORT};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

const MAX_RECENT_TRANSFERS: usize = 12;
const INITIAL_RECONNECT_BACKOFF_SECS: u64 = 3;
const MAX_RECONNECT_BACKOFF_SECS: u64 = 30;
const GRACEFUL_STOP_TIMEOUT_MS: u64 = 3000;
const GRACEFUL_STOP_POLL_MS: u64 = 100;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentCheck {
    pub winfsp_installed: bool,
    pub rclone_found: bool,
    pub rclone_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ActiveTransfer {
    pub name: String,
    pub size: u64,
    pub bytes: u64,
    pub percentage: u64,
    pub speed_bytes_per_sec: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TransferHistoryItem {
    pub name: String,
    pub size: u64,
    pub bytes: u64,
    pub succeeded: bool,
    pub error: Option<String>,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MountStatus {
    pub mounted: bool,
    pub reconnecting: bool,
    pub reconnect_attempts: u32,
    pub drive_letter: String,
    pub mount_point: String,
    pub cache_dir: String,
    pub cache_used_bytes: u64,
    pub uploads_queued: u64,
    pub uploads_in_progress: u64,
    pub transfers_active: u64,
    pub transfers_succeeded: u64,
    pub transfers_failed: u64,
    pub speed_bytes_per_sec: f64,
    pub active_transfers: Vec<ActiveTransfer>,
    pub recent_transfers: Vec<TransferHistoryItem>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct StatusSnapshot {
    pub mounted: bool,
    pub reconnecting: bool,
    pub reconnect_attempts: u32,
    pub drive_letter: String,
    pub rc_port: u16,
    pub last_error: Option<String>,
}

pub struct RcloneManager {
    child: Option<Child>,
    active_drive_letter: Option<String>,
    rc_port: u16,
    last_error: Option<String>,
    desired_mounted: bool,
    reconnect_attempts: u32,
    next_reconnect_at: Option<Instant>,
    started_at: Option<Instant>,
}

impl Default for RcloneManager {
    fn default() -> Self {
        Self {
            child: None,
            active_drive_letter: None,
            rc_port: DEFAULT_RC_PORT,
            last_error: None,
            desired_mounted: false,
            reconnect_attempts: 0,
            next_reconnect_at: None,
            started_at: None,
        }
    }
}

pub fn reconnect_backoff_secs(attempt: u32) -> u64 {
    let shift = attempt.saturating_sub(1).min(4);
    (INITIAL_RECONNECT_BACKOFF_SECS << shift).min(MAX_RECONNECT_BACKOFF_SECS)
}

pub fn check_environment() -> EnvironmentCheck {
    let rclone = find_rclone_binary();
    EnvironmentCheck {
        winfsp_installed: is_winfsp_installed(),
        rclone_found: rclone.is_some(),
        rclone_path: rclone.map(|p| p.to_string_lossy().to_string()),
    }
}

pub fn is_winfsp_installed() -> bool {
    #[cfg(windows)]
    {
        let candidates = [
            Path::new(r"C:\Program Files (x86)\WinFsp\bin\winfsp-x64.dll"),
            Path::new(r"C:\Program Files\WinFsp\bin\winfsp-x64.dll"),
            Path::new(r"C:\Program Files (x86)\WinFsp\bin\winfsp-a64.dll"),
        ];
        candidates.iter().any(|p| p.exists())
    }
    #[cfg(not(windows))]
    {
        true
    }
}

pub fn find_rclone_binary() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [
                dir.join("rclone.exe"),
                dir.join("bin").join("rclone.exe"),
                dir.join("resources").join("rclone.exe"),
            ] {
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(if cfg!(windows) { "rclone.exe" } else { "rclone" });
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn build_webdav_url(server_url: &str, username: &str) -> String {
    format!(
        "{}/remote.php/dav/files/{}/",
        server_url.trim_end_matches('/'),
        username.trim()
    )
}

pub fn rclone_log_file_path() -> PathBuf {
    app_data_root().join("rclone.log")
}

pub fn build_mount_args(cfg: &AppConfig, rc_port: u16, log_file: &Path) -> Vec<String> {
    let mount_point = format!("{}:", cfg.drive_letter.trim_end_matches(':'));
    vec![
        "mount".to_string(),
        "bmicloud:".to_string(),
        mount_point,
        "--vfs-cache-mode".to_string(),
        "full".to_string(),
        "--cache-dir".to_string(),
        cfg.cache_dir.clone(),
        "--vfs-cache-max-size".to_string(),
        cfg.vfs_cache_max_size.clone(),
        "--vfs-cache-max-age".to_string(),
        cfg.vfs_cache_max_age.clone(),
        "--vfs-cache-min-free-space".to_string(),
        cfg.vfs_cache_min_free_space.clone(),
        "--vfs-cache-poll-interval".to_string(),
        "1m".to_string(),
        "--vfs-write-back".to_string(),
        "5s".to_string(),
        "--vfs-read-chunk-size".to_string(),
        "8M".to_string(),
        "--vfs-read-chunk-size-limit".to_string(),
        "64M".to_string(),
        "--vfs-fast-fingerprint".to_string(),
        "--dir-cache-time".to_string(),
        "10m".to_string(),
        "--poll-interval".to_string(),
        "1m".to_string(),
        "--transfers".to_string(),
        "4".to_string(),
        "--checkers".to_string(),
        "8".to_string(),
        "--retries".to_string(),
        "10".to_string(),
        "--retries-sleep".to_string(),
        "5s".to_string(),
        "--low-level-retries".to_string(),
        "20".to_string(),
        "--timeout".to_string(),
        "1m".to_string(),
        "--contimeout".to_string(),
        "30s".to_string(),
        "--tpslimit".to_string(),
        "10".to_string(),
        "--tpslimit-burst".to_string(),
        "20".to_string(),
        "--volname".to_string(),
        "BMI Cloud".to_string(),
        "--log-file".to_string(),
        log_file.to_string_lossy().to_string(),
        "--log-level".to_string(),
        "INFO".to_string(),
        "--rc".to_string(),
        "--rc-addr".to_string(),
        format!("127.0.0.1:{rc_port}"),
        "--rc-no-auth".to_string(),
    ]
}

fn obscure_password(rclone_bin: &Path, plain_password: &str) -> Result<String, String> {
    let mut cmd = Command::new(rclone_bin);
    cmd.arg("obscure")
        .arg(plain_password)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd
        .output()
        .map_err(|e| format!("Gagal menjalankan rclone obscure: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("rclone obscure gagal: {}", stderr.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[cfg(windows)]
fn file_physical_disk_size(path: &Path, fallback_len: u64) -> u64 {
    use windows_sys::Win32::Storage::FileSystem::{GetCompressedFileSizeW, INVALID_FILE_SIZE};

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut high: u32 = 0;
    // SAFETY: `wide` is a valid null-terminated UTF-16 path and `high` is a valid pointer.
    let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
    if low == INVALID_FILE_SIZE && std::io::Error::last_os_error().raw_os_error() != Some(0) {
        return fallback_len;
    }
    ((high as u64) << 32) | (low as u64)
}

#[cfg(not(windows))]
fn file_physical_disk_size(_path: &Path, fallback_len: u64) -> u64 {
    fallback_len
}

pub fn directory_size_bytes(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let p = entry.path();
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                total = total.saturating_add(file_physical_disk_size(&p, meta.len()));
            } else if meta.is_dir() {
                total = total.saturating_add(directory_size_bytes(&p));
            }
        }
    }
    total
}

pub fn clear_cache_dir(cache_dir: &Path) -> Result<(), String> {
    if !cache_dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(cache_dir).map_err(|e| format!("Gagal membaca folder cache: {e}"))? {
        let entry = entry.map_err(|e| format!("Gagal membaca entri cache: {e}"))?;
        let p = entry.path();
        if p.is_dir() {
            fs::remove_dir_all(&p)
                .map_err(|e| format!("Gagal menghapus folder cache {}: {e}", p.display()))?;
        } else {
            fs::remove_file(&p)
                .map_err(|e| format!("Gagal menghapus file cache {}: {e}", p.display()))?;
        }
    }
    Ok(())
}

#[derive(Debug, Default)]
struct ParsedCoreStats {
    active_transfers: Vec<ActiveTransfer>,
    transfers_succeeded: u64,
    transfers_failed: u64,
    speed_bytes_per_sec: f64,
    last_error: Option<String>,
}

#[derive(Debug, Default)]
struct ParsedVfsStats {
    disk_cache_bytes_used: Option<u64>,
    uploads_queued: u64,
    uploads_in_progress: u64,
    errored_files: u64,
}

fn parse_core_stats(json: &serde_json::Value) -> ParsedCoreStats {
    let mut stats = ParsedCoreStats::default();
    if let Some(arr) = json.get("transferring").and_then(|v| v.as_array()) {
        for item in arr {
            let name = item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("File")
                .to_string();
            let size = item.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
            let bytes = item.get("bytes").and_then(|v| v.as_u64()).unwrap_or(0);
            let percentage = item
                .get("percentage")
                .and_then(|v| v.as_u64())
                .unwrap_or_else(|| bytes.saturating_mul(100).checked_div(size).unwrap_or(0));
            let speed = item
                .get("speedAvg")
                .or_else(|| item.get("speed"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            stats.active_transfers.push(ActiveTransfer {
                name,
                size,
                bytes,
                percentage: percentage.min(100),
                speed_bytes_per_sec: speed,
            });
        }
    }

    stats.transfers_succeeded = json.get("transfers").and_then(|v| v.as_u64()).unwrap_or(0);
    stats.transfers_failed = json.get("errors").and_then(|v| v.as_u64()).unwrap_or(0);
    stats.speed_bytes_per_sec = json.get("speed").and_then(|v| v.as_f64()).unwrap_or(0.0);
    if let Some(err) = json.get("lastError").and_then(|v| v.as_str()) {
        let trimmed = err.trim();
        if !trimmed.is_empty() {
            stats.last_error = Some(trimmed.to_string());
        }
    }
    stats
}

fn parse_vfs_stats(json: &serde_json::Value) -> ParsedVfsStats {
    let mut out = ParsedVfsStats::default();
    if let Some(disk_cache) = json.get("diskCache") {
        out.disk_cache_bytes_used = disk_cache.get("bytesUsed").and_then(|v| v.as_u64());
        out.uploads_queued = disk_cache
            .get("uploadsQueued")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        out.uploads_in_progress = disk_cache
            .get("uploadsInProgress")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        out.errored_files = disk_cache
            .get("erroredFiles")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
    }
    out
}

fn parse_transferred_history(json: &serde_json::Value) -> Vec<TransferHistoryItem> {
    let Some(arr) = json.get("transferred").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut items: Vec<TransferHistoryItem> = Vec::with_capacity(MAX_RECENT_TRANSFERS);
    for item in arr.iter().rev() {
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("File")
            .to_string();
        let size = item.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let bytes = item.get("bytes").and_then(|v| v.as_u64()).unwrap_or(size);
        let error = item
            .get("error")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let completed_at = item
            .get("completed_at")
            .and_then(|v| v.as_str())
            .map(str::to_string);

        // Merge consecutive chunk entries for the same file when both succeeded.
        if let Some(prev) = items.last_mut() {
            if prev.name == name && prev.succeeded && error.is_none() {
                prev.bytes = prev.bytes.saturating_add(bytes).min(size.max(prev.bytes));
                continue;
            }
        }

        items.push(TransferHistoryItem {
            name,
            size,
            bytes,
            succeeded: error.is_none(),
            error,
            completed_at,
        });
        if items.len() >= MAX_RECENT_TRANSFERS {
            break;
        }
    }
    items
}

pub async fn send_rc_quit(rc_port: u16) {
    let url = format!("http://127.0.0.1:{rc_port}/core/quit");
    if let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_millis(800))
        .build()
    {
        let _ = client.post(&url).send().await;
    }
}

pub async fn build_mount_status(snapshot: StatusSnapshot, cfg: &AppConfig) -> MountStatus {
    let mount_point = format!("{}:\\", snapshot.drive_letter.trim_end_matches(':'));
    let mut stats = ParsedCoreStats::default();
    let mut vfs_stats = ParsedVfsStats::default();
    let mut recent_transfers = Vec::new();

    if snapshot.mounted {
        if let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_millis(800))
            .build()
        {
            let stats_url = format!("http://127.0.0.1:{}/core/stats", snapshot.rc_port);
            if let Ok(resp) = client.post(&stats_url).send().await {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    stats = parse_core_stats(&json);
                }
            }

            let vfs_url = format!("http://127.0.0.1:{}/vfs/stats", snapshot.rc_port);
            if let Ok(resp) = client.post(&vfs_url).send().await {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    vfs_stats = parse_vfs_stats(&json);
                }
            }

            let history_url = format!("http://127.0.0.1:{}/core/transferred", snapshot.rc_port);
            if let Ok(resp) = client.post(&history_url).send().await {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    recent_transfers = parse_transferred_history(&json);
                }
            }
        }
    }

    // Prefer rclone's exact sparse-aware diskCache.bytesUsed; fall back to physical disk size scan.
    let cache_used_bytes = vfs_stats
        .disk_cache_bytes_used
        .unwrap_or_else(|| directory_size_bytes(Path::new(&cfg.cache_dir)));

    let transfers_failed = stats.transfers_failed.max(vfs_stats.errored_files);
    let last_error = stats.last_error.or(snapshot.last_error);

    MountStatus {
        mounted: snapshot.mounted,
        reconnecting: snapshot.reconnecting,
        reconnect_attempts: snapshot.reconnect_attempts,
        drive_letter: snapshot.drive_letter,
        mount_point,
        cache_dir: cfg.cache_dir.clone(),
        cache_used_bytes,
        uploads_queued: vfs_stats.uploads_queued,
        uploads_in_progress: vfs_stats.uploads_in_progress,
        transfers_active: stats.active_transfers.len() as u64,
        transfers_succeeded: stats.transfers_succeeded,
        transfers_failed,
        speed_bytes_per_sec: stats.speed_bytes_per_sec,
        active_transfers: stats.active_transfers,
        recent_transfers,
        last_error,
    }
}

impl RcloneManager {
    pub fn rc_port(&self) -> u16 {
        self.rc_port
    }

    pub fn is_running(&mut self) -> bool {
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(None) => {
                    if let Some(started) = self.started_at {
                        if started.elapsed() >= Duration::from_secs(15) {
                            self.reconnect_attempts = 0;
                        }
                    }
                    return true;
                }
                Ok(Some(status)) => {
                    self.last_error = Some(format!("Koneksi drive terputus (kode: {status})."));
                    self.child = None;
                    self.active_drive_letter = None;
                    self.started_at = None;
                    if self.desired_mounted {
                        self.schedule_reconnect();
                    }
                }
                Err(e) => {
                    self.last_error = Some(format!("Gagal memeriksa proses rclone: {e}"));
                    self.child = None;
                    self.active_drive_letter = None;
                    self.started_at = None;
                    if self.desired_mounted {
                        self.schedule_reconnect();
                    }
                }
            }
        }
        false
    }

    pub fn snapshot(&mut self, cfg: &AppConfig) -> StatusSnapshot {
        let mounted = self.is_running();
        let reconnecting = !mounted && self.desired_mounted;
        let drive_letter = self
            .active_drive_letter
            .clone()
            .unwrap_or_else(|| cfg.drive_letter.clone());
        StatusSnapshot {
            mounted,
            reconnecting,
            reconnect_attempts: self.reconnect_attempts,
            drive_letter,
            rc_port: self.rc_port,
            last_error: self.last_error.clone(),
        }
    }

    fn schedule_reconnect(&mut self) {
        self.reconnect_attempts = self.reconnect_attempts.saturating_add(1);
        let delay = reconnect_backoff_secs(self.reconnect_attempts);
        self.next_reconnect_at = Some(Instant::now() + Duration::from_secs(delay));
    }

    pub fn should_attempt_reconnect(&mut self) -> bool {
        if !self.desired_mounted || self.is_running() {
            return false;
        }
        match self.next_reconnect_at {
            Some(at) => Instant::now() >= at,
            None => true,
        }
    }

    pub fn start_mount(
        &mut self,
        cfg: &AppConfig,
        username: &str,
        app_password: &str,
    ) -> Result<(), String> {
        self.desired_mounted = true;
        if self.is_running() {
            return Ok(());
        }

        if !is_winfsp_installed() {
            let msg = "WinFsp belum terpasang. Silakan instal WinFsp terlebih dahulu lalu coba lagi."
                .to_string();
            self.last_error = Some(msg.clone());
            self.desired_mounted = false;
            return Err(msg);
        }

        let rclone_bin = find_rclone_binary().ok_or_else(|| {
            let msg = "rclone.exe tidak ditemukan. Jalankan scripts/prepare-deps.ps1 atau pasang rclone di PATH."
                .to_string();
            self.last_error = Some(msg.clone());
            self.desired_mounted = false;
            msg
        })?;

        fs::create_dir_all(&cfg.cache_dir)
            .map_err(|e| format!("Gagal membuat folder cache {}: {e}", cfg.cache_dir))?;

        let log_file = rclone_log_file_path();
        if let Some(parent) = log_file.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let obscured = obscure_password(&rclone_bin, app_password)?;
        let webdav_url = build_webdav_url(&cfg.server_url, username);
        let args = build_mount_args(cfg, self.rc_port, &log_file);

        let mut cmd = Command::new(&rclone_bin);
        cmd.args(&args)
            .env("RCLONE_CONFIG_BMICLOUD_TYPE", "webdav")
            .env("RCLONE_CONFIG_BMICLOUD_URL", &webdav_url)
            .env("RCLONE_CONFIG_BMICLOUD_VENDOR", "nextcloud")
            .env("RCLONE_CONFIG_BMICLOUD_USER", username)
            .env("RCLONE_CONFIG_BMICLOUD_PASS", obscured)
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        match cmd.spawn() {
            Ok(child) => {
                self.child = Some(child);
                self.active_drive_letter = Some(cfg.drive_letter.clone());
                self.started_at = Some(Instant::now());
                self.next_reconnect_at = None;
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                let msg = format!("Gagal menjalankan rclone mount: {e}");
                self.last_error = Some(msg.clone());
                self.schedule_reconnect();
                Err(msg)
            }
        }
    }

    pub fn take_child_for_stop(&mut self) -> (Option<Child>, u16) {
        self.desired_mounted = false;
        self.reconnect_attempts = 0;
        self.next_reconnect_at = None;
        self.started_at = None;
        self.active_drive_letter = None;
        (self.child.take(), self.rc_port)
    }

    pub fn stop_mount_force(&mut self) {
        let (child, _) = self.take_child_for_stop();
        if let Some(mut child) = child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub async fn stop_child_gracefully(mut child: Option<Child>, rc_port: u16) {
    let Some(ref mut proc) = child else {
        return;
    };

    send_rc_quit(rc_port).await;

    let deadline = Instant::now() + Duration::from_millis(GRACEFUL_STOP_TIMEOUT_MS);
    while Instant::now() < deadline {
        if let Ok(Some(_)) = proc.try_wait() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(GRACEFUL_STOP_POLL_MS)).await;
    }

    let _ = proc.kill();
    let _ = proc.wait();
}

impl Drop for RcloneManager {
    fn drop(&mut self) {
        self.stop_mount_force();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::tempdir;

    #[test]
    fn builds_nextcloud_webdav_url() {
        assert_eq!(
            build_webdav_url("https://cloud.bmigroup.co.id/", "arraz"),
            "https://cloud.bmigroup.co.id/remote.php/dav/files/arraz/"
        );
    }

    #[test]
    fn builds_resilient_full_vfs_mount_args() {
        let cfg = AppConfig {
            drive_letter: "B".to_string(),
            cache_dir: r"C:\Users\test\AppData\Local\BMICloud\cache".to_string(),
            vfs_cache_max_size: "10G".to_string(),
            vfs_cache_max_age: "24h".to_string(),
            vfs_cache_min_free_space: "5G".to_string(),
            ..Default::default()
        };

        let args = build_mount_args(&cfg, 55721, Path::new(r"C:\Temp\rclone.log"));
        assert_eq!(args[0], "mount");
        assert_eq!(args[1], "bmicloud:");
        assert_eq!(args[2], "B:");
        assert!(args.contains(&"full".to_string()));
        assert!(args.contains(&"8M".to_string()));
        assert!(args.contains(&"64M".to_string()));
        assert!(args.contains(&"--retries".to_string()));
        assert!(args.contains(&"--low-level-retries".to_string()));
        assert!(args.contains(&"--tpslimit".to_string()));
        assert!(args.contains(&"--log-file".to_string()));
        assert!(args.contains(&"BMI Cloud".to_string()));
    }

    #[test]
    fn computes_bounded_exponential_reconnect_backoff() {
        assert_eq!(reconnect_backoff_secs(1), 3);
        assert_eq!(reconnect_backoff_secs(2), 6);
        assert_eq!(reconnect_backoff_secs(3), 12);
        assert_eq!(reconnect_backoff_secs(4), 24);
        assert_eq!(reconnect_backoff_secs(5), 30);
        assert_eq!(reconnect_backoff_secs(10), 30);
    }

    #[test]
    fn parses_vfs_stats_sparse_bytes_used() {
        let vfs_json = json!({
            "diskCache": {
                "bytesUsed": 87366572,
                "uploadsQueued": 2,
                "uploadsInProgress": 1,
                "erroredFiles": 0
            }
        });
        let parsed = parse_vfs_stats(&vfs_json);
        assert_eq!(parsed.disk_cache_bytes_used, Some(87_366_572));
        assert_eq!(parsed.uploads_queued, 2);
        assert_eq!(parsed.uploads_in_progress, 1);
        assert_eq!(parsed.errored_files, 0);
    }

    #[test]
    fn parses_and_merges_chunked_transferred_history() {
        let stats_json = json!({
            "transfers": 7,
            "errors": 1,
            "speed": 2048000.0,
            "lastError": "429 Too Many Requests",
            "transferring": [
                {
                    "name": "Laporan/Q4.xlsx",
                    "size": 1000,
                    "bytes": 450,
                    "percentage": 45,
                    "speedAvg": 512000.0
                }
            ]
        });
        let stats = parse_core_stats(&stats_json);
        assert_eq!(stats.transfers_succeeded, 7);
        assert_eq!(stats.transfers_failed, 1);
        assert_eq!(stats.last_error.as_deref(), Some("429 Too Many Requests"));
        assert_eq!(stats.active_transfers.len(), 1);
        assert_eq!(stats.active_transfers[0].name, "Laporan/Q4.xlsx");
        assert_eq!(stats.active_transfers[0].percentage, 45);

        let history_json = json!({
            "transferred": [
                { "name": "video.mp4", "size": 280000000, "bytes": 19900000, "error": "", "completed_at": "2026-12-24T09:00:00Z" },
                { "name": "video.mp4", "size": 280000000, "bytes": 71, "error": "", "completed_at": "2026-12-24T09:00:01Z" },
                { "name": "fail.docx", "size": 2048, "bytes": 0, "error": "connection reset", "completed_at": "2026-12-24T09:01:00Z" }
            ]
        });
        let history = parse_transferred_history(&history_json);
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].name, "fail.docx");
        assert!(!history[0].succeeded);
        assert_eq!(history[0].error.as_deref(), Some("connection reset"));
        assert_eq!(history[1].name, "video.mp4");
        assert!(history[1].succeeded);
        assert_eq!(history[1].bytes, 19_900_071);
        assert_eq!(history[1].size, 280_000_000);
    }

    #[test]
    fn measures_and_clears_cache_directory() {
        let dir = tempdir().unwrap();
        let nested = dir.path().join("vfs");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("doc.bin"), vec![1u8; 512]).unwrap();
        fs::write(dir.path().join("meta.json"), vec![2u8; 128]).unwrap();

        assert!(directory_size_bytes(dir.path()) > 0);
        clear_cache_dir(dir.path()).unwrap();
        assert_eq!(directory_size_bytes(dir.path()), 0);
    }
}
