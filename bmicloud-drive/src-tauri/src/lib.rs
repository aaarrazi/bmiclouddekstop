mod auth;
mod config;
mod credentials;
mod rclone;

use crate::config::{apply_windows_autostart, load_config, save_config, AppConfig};
use crate::credentials::{delete_app_password, load_app_password, save_app_password};
use crate::rclone::{
    build_mount_status, check_environment, clear_cache_dir, send_rc_quit, stop_child_gracefully,
    EnvironmentCheck, MountStatus, RcloneManager,
};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, State, WindowEvent};
use tokio::sync::Mutex;

const WATCHDOG_INTERVAL_SECS: u64 = 4;

pub struct AppState {
    config: Mutex<AppConfig>,
    rclone: Mutex<RcloneManager>,
    login_cancel: Arc<AtomicBool>,
}

async fn current_mount_status(state: &AppState) -> MountStatus {
    let cfg = state.config.lock().await.clone();
    let snapshot = {
        let mut manager = state.rclone.lock().await;
        manager.snapshot(&cfg)
    };
    build_mount_status(snapshot, &cfg).await
}

async fn stop_mount_gracefully(state: &AppState) {
    let (child, rc_port) = {
        let mut manager = state.rclone.lock().await;
        manager.take_child_for_stop()
    };
    stop_child_gracefully(child, rc_port).await;
}

#[tauri::command]
async fn get_config(state: State<'_, AppState>) -> Result<AppConfig, String> {
    Ok(state.config.lock().await.clone())
}

#[tauri::command]
async fn get_environment() -> Result<EnvironmentCheck, String> {
    Ok(check_environment())
}

#[tauri::command]
async fn get_status(state: State<'_, AppState>) -> Result<MountStatus, String> {
    Ok(current_mount_status(&state).await)
}

#[tauri::command]
async fn start_login(state: State<'_, AppState>) -> Result<AppConfig, String> {
    let server_url = state.config.lock().await.server_url.clone();
    let creds = auth::run_nextcloud_login_flow(&server_url, state.login_cancel.clone()).await?;
    save_app_password(&creds.login_name, &creds.app_password)?;

    let mut cfg = state.config.lock().await;
    cfg.username = Some(creds.login_name.clone());
    save_config(&cfg)?;
    let _ = apply_windows_autostart(cfg.auto_start);
    let cfg_clone = cfg.clone();
    drop(cfg);

    let mut manager = state.rclone.lock().await;
    let _ = manager.start_mount(&cfg_clone, &creds.login_name, &creds.app_password);
    Ok(cfg_clone)
}

#[tauri::command]
async fn cancel_login(state: State<'_, AppState>) -> Result<(), String> {
    state.login_cancel.store(true, Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
async fn mount_drive(state: State<'_, AppState>) -> Result<MountStatus, String> {
    let cfg = state.config.lock().await.clone();
    let username = cfg
        .username
        .clone()
        .ok_or_else(|| "Anda belum login ke BMI Cloud.".to_string())?;
    let password = load_app_password(&username)?
        .ok_or_else(|| "Kredensial tidak ditemukan. Silakan login ulang.".to_string())?;

    {
        let mut manager = state.rclone.lock().await;
        manager.start_mount(&cfg, &username, &password)?;
    }
    Ok(current_mount_status(&state).await)
}

#[tauri::command]
async fn unmount_drive(state: State<'_, AppState>) -> Result<MountStatus, String> {
    stop_mount_gracefully(&state).await;
    Ok(current_mount_status(&state).await)
}

#[tauri::command]
async fn clear_cache(state: State<'_, AppState>) -> Result<MountStatus, String> {
    let cfg = state.config.lock().await.clone();
    let was_running = {
        let mut manager = state.rclone.lock().await;
        manager.is_running()
    };
    if was_running {
        stop_mount_gracefully(&state).await;
    }

    clear_cache_dir(Path::new(&cfg.cache_dir))?;

    if was_running {
        if let Some(username) = cfg.username.clone() {
            if let Ok(Some(password)) = load_app_password(&username) {
                let mut manager = state.rclone.lock().await;
                manager.start_mount(&cfg, &username, &password)?;
            }
        }
    }

    Ok(current_mount_status(&state).await)
}

#[tauri::command]
async fn open_drive(state: State<'_, AppState>) -> Result<(), String> {
    let cfg = state.config.lock().await.clone();
    let path = format!("{}:\\", cfg.drive_letter.trim_end_matches(':'));
    open::that(&path).map_err(|e| format!("Gagal membuka drive {path}: {e}"))
}

#[tauri::command]
async fn logout(state: State<'_, AppState>) -> Result<AppConfig, String> {
    stop_mount_gracefully(&state).await;

    let mut cfg = state.config.lock().await;
    if let Some(username) = cfg.username.take() {
        let _ = delete_app_password(&username);
    }
    save_config(&cfg)?;
    Ok(cfg.clone())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_config = load_config();
    let app_state = AppState {
        config: Mutex::new(initial_config.clone()),
        rclone: Mutex::new(RcloneManager::default()),
        login_cancel: Arc::new(AtomicBool::new(false)),
    };

    tauri::Builder::default()
        .manage(app_state)
        .setup(move |app| {
            let show_item =
                MenuItem::with_id(app, "show", "Buka BMI Cloud Dekstop", true, None::<&str>)?;
            let open_drive_item =
                MenuItem::with_id(app, "open_drive", "Buka Drive B:\\", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Keluar", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &open_drive_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("BMI Cloud Dekstop")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                    "open_drive" => {
                        let cfg = load_config();
                        let path = format!("{}:\\", cfg.drive_letter.trim_end_matches(':'));
                        let _ = open::that(path);
                    }
                    "quit" => {
                        let state = app.state::<AppState>();
                        tauri::async_runtime::block_on(async {
                            stop_mount_gracefully(&state).await;
                        });
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            tray_builder.build(app)?;

            // Auto-mount on startup when user is already signed in, cleaning up any stale rclone first.
            if let Some(username) = initial_config.username.clone() {
                if let Ok(Some(password)) = load_app_password(&username) {
                    let handle = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        let state = handle.state::<AppState>();
                        let rc_port = state.rclone.lock().await.rc_port();
                        send_rc_quit(rc_port).await;
                        tokio::time::sleep(Duration::from_millis(400)).await;

                        let cfg = state.config.lock().await.clone();
                        let mut manager = state.rclone.lock().await;
                        let _ = manager.start_mount(&cfg, &username, &password);
                    });
                }
            }

            // Background auto-reconnect watchdog to recover from dropped connections or sleep/wake.
            let watchdog_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(WATCHDOG_INTERVAL_SECS)).await;
                    let state = watchdog_handle.state::<AppState>();
                    let cfg = state.config.lock().await.clone();
                    let Some(username) = cfg.username.clone() else {
                        continue;
                    };
                    let mut manager = state.rclone.lock().await;
                    if manager.should_attempt_reconnect() {
                        if let Ok(Some(password)) = load_app_password(&username) {
                            let _ = manager.start_mount(&cfg, &username, &password);
                        }
                    }
                }
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            get_environment,
            get_status,
            start_login,
            cancel_login,
            mount_drive,
            unmount_drive,
            clear_cache,
            open_drive,
            logout,
        ])
        .run(tauri::generate_context!())
        .expect("error while running BMI Cloud Dekstop");
}
