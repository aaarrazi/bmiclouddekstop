use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_SERVER_URL: &str = "https://cloud.bmigroup.co.id";
pub const DEFAULT_DRIVE_LETTER: &str = "B";
pub const DEFAULT_CACHE_MAX_SIZE: &str = "10G";
pub const DEFAULT_CACHE_MAX_AGE: &str = "24h";
pub const DEFAULT_CACHE_MIN_FREE_SPACE: &str = "5G";
pub const DEFAULT_RC_PORT: u16 = 55721;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub server_url: String,
    pub drive_letter: String,
    pub cache_dir: String,
    pub vfs_cache_max_size: String,
    pub vfs_cache_max_age: String,
    pub vfs_cache_min_free_space: String,
    pub auto_start: bool,
    pub username: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            server_url: DEFAULT_SERVER_URL.to_string(),
            drive_letter: DEFAULT_DRIVE_LETTER.to_string(),
            cache_dir: default_cache_dir().to_string_lossy().to_string(),
            vfs_cache_max_size: DEFAULT_CACHE_MAX_SIZE.to_string(),
            vfs_cache_max_age: DEFAULT_CACHE_MAX_AGE.to_string(),
            vfs_cache_min_free_space: DEFAULT_CACHE_MIN_FREE_SPACE.to_string(),
            auto_start: true,
            username: None,
        }
    }
}

pub fn app_data_root() -> PathBuf {
    if let Some(base) = BaseDirs::new() {
        return base.data_local_dir().join("BMICloud");
    }
    PathBuf::from("BMICloud")
}

pub fn default_cache_dir() -> PathBuf {
    app_data_root().join("cache")
}

pub fn config_file_path() -> PathBuf {
    app_data_root().join("config.json")
}

pub fn normalize_drive_letter(input: &str) -> Result<String, String> {
    let trimmed = input.trim().trim_end_matches([':', '\\', '/']);
    let mut chars = trimmed.chars();
    let Some(ch) = chars.next() else {
        return Err("Huruf drive tidak boleh kosong.".to_string());
    };
    if chars.next().is_some() || !ch.is_ascii_alphabetic() {
        return Err("Huruf drive harus berupa satu huruf A-Z.".to_string());
    }
    let upper = ch.to_ascii_uppercase();
    if upper == 'A' || upper == 'C' {
        return Err("Huruf drive A: dan C: dicadangkan oleh Windows.".to_string());
    }
    Ok(upper.to_string())
}

pub fn load_config_from(path: &Path) -> AppConfig {
    let Ok(raw) = fs::read_to_string(path) else {
        return AppConfig::default();
    };
    let mut cfg: AppConfig = serde_json::from_str(&raw).unwrap_or_default();
    cfg.server_url = DEFAULT_SERVER_URL.to_string();
    if normalize_drive_letter(&cfg.drive_letter).is_err() {
        cfg.drive_letter = DEFAULT_DRIVE_LETTER.to_string();
    } else {
        cfg.drive_letter = normalize_drive_letter(&cfg.drive_letter).unwrap();
    }
    if cfg.cache_dir.trim().is_empty() {
        cfg.cache_dir = default_cache_dir().to_string_lossy().to_string();
    }
    cfg
}

pub fn save_config_to(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Gagal membuat folder konfigurasi: {e}"))?;
    }
    let serialized = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Gagal serialisasi konfigurasi: {e}"))?;
    fs::write(path, serialized).map_err(|e| format!("Gagal menyimpan konfigurasi: {e}"))
}

pub fn load_config() -> AppConfig {
    load_config_from(&config_file_path())
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    save_config_to(&config_file_path(), cfg)
}

#[cfg(windows)]
pub fn apply_windows_autostart(enabled: bool) -> Result<(), String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (run_key, _) = hkcu
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .map_err(|e| format!("Gagal membuka registry startup: {e}"))?;

    if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Gagal membaca lokasi executable: {e}"))?;
        let value = format!("\"{}\"", exe.display());
        run_key
            .set_value("BMICloudDrive", &value)
            .map_err(|e| format!("Gagal mengaktifkan auto-start: {e}"))?;
    } else {
        let _ = run_key.delete_value("BMICloudDrive");
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn apply_windows_autostart(_enabled: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn normalizes_valid_drive_letters_and_rejects_reserved() {
        assert_eq!(normalize_drive_letter("b").unwrap(), "B");
        assert_eq!(normalize_drive_letter(" G:\\ ").unwrap(), "G");
        assert!(normalize_drive_letter("C").is_err());
        assert!(normalize_drive_letter("A:").is_err());
        assert!(normalize_drive_letter("1").is_err());
        assert!(normalize_drive_letter("").is_err());
    }

    #[test]
    fn saves_and_loads_config_with_locked_server_url() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.json");
        let cfg = AppConfig {
            drive_letter: "G".to_string(),
            vfs_cache_max_size: "20G".to_string(),
            username: Some("budi".to_string()),
            ..Default::default()
        };

        save_config_to(&path, &cfg).unwrap();
        let loaded = load_config_from(&path);

        assert_eq!(loaded.server_url, DEFAULT_SERVER_URL);
        assert_eq!(loaded.drive_letter, "G");
        assert_eq!(loaded.vfs_cache_max_size, "20G");
        assert_eq!(loaded.username.as_deref(), Some("budi"));
    }
}
