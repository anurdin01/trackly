use crate::commands::{self, CommandSnapshot, CommandState, ExportRecord, SessionPreviewRecord};
use crate::upload::{BitbucketAppPasswordAuth, BitbucketUploadConfig};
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
            "age1q9d7s7j2f5mxn8f3v8v0g7d6xk2yq7m3m2xg3x03n7p9y6mmc9us2x4k7h".to_string()
        })
    })
    .as_str()
}

fn bitbucket_upload_config() -> Result<BitbucketUploadConfig, String> {
    let workspace = std::env::var("TRACKLY_BITBUCKET_WORKSPACE")
        .map_err(|_| "TRACKLY_BITBUCKET_WORKSPACE is not set".to_string())?;
    let repo_slug = std::env::var("TRACKLY_BITBUCKET_REPO")
        .map_err(|_| "TRACKLY_BITBUCKET_REPO is not set".to_string())?;
    let username = std::env::var("TRACKLY_BITBUCKET_USERNAME")
        .map_err(|_| "TRACKLY_BITBUCKET_USERNAME is not set".to_string())?;
    let app_password = std::env::var("TRACKLY_BITBUCKET_APP_PASSWORD")
        .map_err(|_| "TRACKLY_BITBUCKET_APP_PASSWORD is not set".to_string())?;

    Ok(BitbucketUploadConfig {
        base_url: std::env::var("TRACKLY_BITBUCKET_BASE_URL")
            .unwrap_or_else(|_| "https://api.bitbucket.org/2.0".to_string()),
        workspace,
        repo_slug,
        branch: std::env::var("TRACKLY_BITBUCKET_BRANCH").unwrap_or_else(|_| "main".to_string()),
        auth: BitbucketAppPasswordAuth {
            username,
            app_password,
        },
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
            .skip_taskbar(true)
            .build()
            .map_err(|error| format!("build timer window: {error}"))?
    };

    window
        .show()
        .map_err(|error| format!("show timer window: {error}"))?;
    let _ = window.unminimize();
    let _ = window.set_focus();

    Ok(())
}

#[tauri::command]
pub fn current_snapshot(app: AppHandle, state: State<'_, CommandState>) -> CommandSnapshot {
    if let Ok(root) = workspace_root(&app) {
        let _ = commands::rollover_if_needed(&state, &root, admin_public_key());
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
        let _ = commands::rollover_if_needed(&state, &root, admin_public_key());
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
pub fn upload_latest_export(state: State<'_, CommandState>) -> Result<ExportRecord, String> {
    let config = bitbucket_upload_config()?;
    commands::upload_latest(&state, &config)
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
        let _ = timer.set_focus();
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
