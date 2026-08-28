use crate::commands::{self, CommandSnapshot, CommandState, ExportRecord, SessionPreviewRecord};
use crate::upload::S3UploadConfig;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub(crate) fn workspace_root(app: &AppHandle) -> Result<PathBuf, String> {
    let app_dir = app
        .path()
        .app_local_data_dir()
        .map_err(|error| format!("app local data dir: {error}"))?;
    Ok(app_dir.join("trackly"))
}

fn admin_public_key() -> &'static str {
    static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    KEY.get_or_init(|| {
        std::env::var("TRACKLY_ADMIN_PUBLIC_KEY").unwrap_or_else(|_| {
            // Fallback for local/dev use only - a real, valid age X25519
            // recipient (the previous placeholder here was not valid
            // Bech32 and made every export/upload fail to encrypt). Set
            // TRACKLY_ADMIN_PUBLIC_KEY to override for a real deployment;
            // the matching private key must be kept by whoever needs to
            // decrypt exports later (see docs/security).
            "age1rg4gp4ydg8rajnqv23qxstv0q28ywelf6h98ngdq948rxte5xa5ql9v3c5".to_string()
        })
    })
    .as_str()
}

fn s3_upload_config() -> Result<S3UploadConfig, String> {
    let endpoint = std::env::var("CONTABO_S3_ENDPOINT")
        .map_err(|_| "CONTABO_S3_ENDPOINT is not set".to_string())?;
    let region = std::env::var("CONTABO_S3_REGION")
        .map_err(|_| "CONTABO_S3_REGION is not set".to_string())?;
    let bucket = std::env::var("CONTABO_S3_BUCKET")
        .map_err(|_| "CONTABO_S3_BUCKET is not set".to_string())?;
    let access_key = std::env::var("CONTABO_S3_ACCESS_KEY")
        .map_err(|_| "CONTABO_S3_ACCESS_KEY is not set".to_string())?;
    let secret_key = std::env::var("CONTABO_S3_SECRET_KEY")
        .map_err(|_| "CONTABO_S3_SECRET_KEY is not set".to_string())?;

    Ok(S3UploadConfig {
        endpoint,
        region,
        bucket,
        access_key,
        secret_key,
    })
}

fn set_timer_window_topmost(app: &AppHandle, enabled: bool) {
    if let Some(timer) = app.get_webview_window("timer") {
        let _ = timer.set_always_on_top(enabled);
    }
}

pub fn show_or_create_report_panel(app: &AppHandle) -> Result<(), String> {
    set_timer_window_topmost(app, false);
    let window = app
        .get_webview_window("main")
        .ok_or("main report window is not available")?;

    let _ = window.emit("trackly:view", "report");
    let _ = window.set_title("Trackly Report Panel");

    window
        .show()
        .map_err(|error| format!("show report window: {error}"))?;
    let _ = window.unminimize();
    let _ = window.center();
    window
        .set_focus()
        .map_err(|error| format!("focus report window: {error}"))?;

    Ok(())
}

pub fn show_or_create_timer_window(app: &AppHandle) -> Result<(), String> {
    let window = if let Some(window) = app.get_webview_window("timer") {
        window
    } else {
        WebviewWindowBuilder::new(app, "timer", WebviewUrl::App("index.html?view=timer".into()))
            .title("Trackly Timer")
            .inner_size(340.0, 372.0)
            .resizable(false)
            .always_on_top(true)
            .decorations(false)
            .shadow(true)
            .build()
            .map_err(|error| format!("build timer window: {error}"))?
    };

    window
        .show()
        .map_err(|error| format!("show timer window: {error}"))?;
    let _ = window.unminimize();

    Ok(())
}

#[tauri::command]
pub fn current_snapshot(app: AppHandle, state: State<'_, CommandState>) -> CommandSnapshot {
    if let Ok(root) = workspace_root(&app) {
        let _ = commands::rollover_if_needed(&state, &root, admin_public_key());
        let _ = commands::sync_runtime_policy(&state, &root);
    }
    commands::current_snapshot(&state)
}

#[tauri::command]
pub fn start_or_resume(
    app: AppHandle,
    state: State<'_, CommandState>,
) -> Result<CommandSnapshot, String> {
    let root = workspace_root(&app)?;
    commands::rollover_if_needed(&state, &root, admin_public_key())?;
    commands::start_or_resume(&state, &root)
}

#[tauri::command]
pub fn pause_recording(app: AppHandle, state: State<'_, CommandState>) -> CommandSnapshot {
    if let Ok(root) = workspace_root(&app) {
        return commands::pause(&state, &root);
    }
    commands::current_snapshot(&state)
}

#[tauri::command]
pub fn stop_recording(
    app: AppHandle,
    state: State<'_, CommandState>,
) -> Result<ExportRecord, String> {
    let root = workspace_root(&app)?;
    commands::stop(&state, &root, admin_public_key())
}

#[tauri::command]
pub fn list_exports(
    app: AppHandle,
    state: State<'_, CommandState>,
) -> Result<Vec<ExportRecord>, String> {
    let root = workspace_root(&app)?;
    commands::exports(&state, &root)
}

#[tauri::command]
pub fn list_session_previews(app: AppHandle) -> Result<Vec<SessionPreviewRecord>, String> {
    let root = workspace_root(&app)?;
    commands::session_previews(&root)
}

#[tauri::command]
pub fn refresh_today_preview(app: AppHandle, state: State<'_, CommandState>) -> Result<(), String> {
    let root = workspace_root(&app)?;
    commands::refresh_today_preview(&state, &root, admin_public_key())
}

#[tauri::command]
pub fn upload_latest_export(
    app: AppHandle,
    state: State<'_, CommandState>,
) -> Result<ExportRecord, String> {
    let root = workspace_root(&app)?;
    let config = s3_upload_config()?;
    commands::upload_latest(&state, &root, admin_public_key(), &config)
}

#[tauri::command]
pub fn open_report_panel(app: AppHandle) -> Result<(), String> {
    show_or_create_report_panel(&app)
}

#[tauri::command]
pub fn close_report_panel(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.emit("trackly:view", "main");
        window
            .hide()
            .map_err(|error| format!("hide report window: {error}"))?;
    }
    set_timer_window_topmost(&app, true);
    if let Some(timer) = app.get_webview_window("timer") {
        let _ = timer.show();
    }
    Ok(())
}

#[tauri::command]
pub fn hide_timer_window(window: WebviewWindow) -> Result<(), String> {
    window
        .hide()
        .map_err(|error| format!("hide timer window: {error}"))?;
    Ok(())
}

#[tauri::command]
pub fn set_window_timer_label(window: WebviewWindow, label: String) -> Result<(), String> {
    window
        .set_title(&label)
        .map_err(|error| format!("set window title: {error}"))?;

    if let Some(tray) = window.app_handle().tray_by_id("main") {
        let tooltip = if label.is_empty() {
            "Trackly".to_string()
        } else {
            label.clone()
        };
        let _ = tray.set_tooltip(Some(tooltip));
    }

    Ok(())
}
