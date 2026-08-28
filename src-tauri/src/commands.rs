use crate::capture::{load_capture_manifest_entries, CaptureWorker};
use crate::storage::{
    list_exports, list_session_previews, read_session_preview, write_encrypted_export,
    write_session_preview,
};
use crate::tracking::RecorderSession;
use crate::types::SessionManifest;
use crate::upload::{upload_export, S3UploadConfig};
use base64::Engine;
use chrono::{Local, TimeZone};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_DAILY_RECORDING_SECONDS: i64 = 8 * 60 * 60;
const IDLE_TIMEOUT_SECONDS: u64 = 3 * 60;
const SLEEP_GAP_SECONDS: i64 = 15;

#[derive(Debug)]
pub struct CommandState {
    inner: Mutex<RecorderRuntime>,
    workspace_root: OnceLock<PathBuf>,
}

#[derive(Debug, Default)]
struct RecorderRuntime {
    current_session: Option<RecorderSession>,
    exports: Vec<ExportRecord>,
    capture_worker: Option<CaptureWorker>,
    session_root: Option<PathBuf>,
    last_policy_check_ts: Option<i64>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct PersistedRuntimeSession {
    current_session: RecorderSession,
    session_root: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct CommandSnapshot {
    pub session_id: Option<String>,
    pub recording_seconds: i64,
    pub paused_seconds: i64,
    pub status: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct ExportRecord {
    pub session_id: String,
    pub status: String,
    pub remote_path: Option<String>,
    pub export_path: String,
    pub manifest_json: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct PreviewScreenshot {
    pub file: String,
    pub captured_at: String,
    pub data_url: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct SessionPreviewRecord {
    pub session_id: String,
    pub status: String,
    pub manifest_json: String,
    pub screenshots: Vec<PreviewScreenshot>,
    pub uploaded: bool,
    pub remote_path: Option<String>,
}

/// Marks a session preview as uploaded, persisted to disk (unlike the
/// in-memory `ExportRecord.status`, which resets to "local" on every app
/// restart) so the Report Calendar can show "already uploaded" reliably.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct UploadMarker {
    remote_path: String,
    uploaded_at: String,
}

fn upload_marker_path(session_root: &Path) -> PathBuf {
    session_root.join("uploaded.json")
}

fn write_upload_marker(session_root: &Path, remote_path: &str, now: i64) -> Result<(), String> {
    let marker = UploadMarker {
        remote_path: remote_path.to_string(),
        uploaded_at: iso_from_ts(now),
    };
    let bytes = serde_json::to_vec_pretty(&marker)
        .map_err(|error| format!("upload marker json: {error}"))?;
    std::fs::write(upload_marker_path(session_root), bytes)
        .map_err(|error| format!("failed to write upload marker: {error}"))
}

fn read_upload_marker(session_root: &Path) -> Option<UploadMarker> {
    let bytes = std::fs::read(upload_marker_path(session_root)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

impl CommandState {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(RecorderRuntime::default()),
            workspace_root: OnceLock::new(),
        }
    }

    pub fn set_workspace_root(&self, workspace_root: PathBuf) {
        let _ = self.workspace_root.set(workspace_root);
    }

    fn workspace_root(&self) -> Option<&Path> {
        self.workspace_root.get().map(PathBuf::as_path)
    }
}

fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn iso_from_ts(ts: i64) -> String {
    let secs = ts.max(0);
    let system_time = UNIX_EPOCH + std::time::Duration::from_secs(secs as u64);
    let datetime = chrono::DateTime::<chrono::Utc>::from(system_time);
    datetime.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn sample_screenshot_bytes() -> Vec<u8> {
    br##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180"><rect width="320" height="180" fill="#0f172a"/><text x="20" y="78" fill="#f8fafc" font-size="22">Trackly Preview</text><text x="20" y="110" fill="#94a3b8" font-size="14">Developer-only captured frame</text></svg>"##.to_vec()
}

fn build_manifest(
    session: &RecorderSession,
    now: i64,
    screenshots: Vec<crate::types::ManifestScreenshot>,
) -> SessionManifest {
    let snapshot = session.snapshot(now);
    SessionManifest {
        schema_version: 1,
        session_id: snapshot.session_id.clone(),
        employee_id: "emp-local".into(),
        employee_label: "Desktop User".into(),
        started_at: iso_from_ts(session.started_at_ts()),
        ended_at: Some(iso_from_ts(now)),
        recording_seconds: snapshot.recording_seconds,
        paused_seconds: snapshot.paused_seconds,
        status: snapshot.status.to_lowercase(),
        status_events: session.status_events().to_vec(),
        screenshots,
    }
}

fn build_sample_screenshots(manifest: &SessionManifest) -> Vec<(PathBuf, Vec<u8>)> {
    manifest
        .screenshots
        .iter()
        .enumerate()
        .map(|(index, screenshot)| {
            let body = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180">
<rect width="320" height="180" fill="#0f172a"/>
<rect x="16" y="16" width="288" height="148" rx="14" fill="#111827" stroke="#334155"/>
<text x="32" y="64" fill="#f8fafc" font-size="22">Capture {}</text>
<text x="32" y="96" fill="#94a3b8" font-size="14">{}</text>
<text x="32" y="124" fill="#94a3b8" font-size="14">Status: {}</text>
</svg>"##,
                index + 1,
                screenshot.captured_at,
                manifest.status
            );
            (PathBuf::from(&screenshot.file), body.into_bytes())
        })
        .collect()
}

fn local_date(ts: i64) -> chrono::NaiveDate {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .unwrap_or_else(|| Local.timestamp_nanos(0))
        .date_naive()
}

fn start_of_local_day_ts(date: chrono::NaiveDate) -> i64 {
    Local
        .from_local_datetime(&date.and_hms_opt(0, 0, 0).expect("midnight must exist"))
        .earliest()
        .or_else(|| {
            Local
                .from_local_datetime(&date.and_hms_opt(0, 0, 0).expect("midnight must exist"))
                .latest()
        })
        .expect("local midnight must resolve")
        .timestamp()
}

fn session_dir(workspace_root: &Path, session_id: &str) -> PathBuf {
    workspace_root.join("session").join(session_id)
}

fn screenshots_dir(workspace_root: &Path, session_id: &str) -> PathBuf {
    session_dir(workspace_root, session_id).join("screenshots")
}

fn active_session_state_path(workspace_root: &Path) -> PathBuf {
    workspace_root.join("runtime").join("active-session.json")
}

fn capture_interval() -> std::time::Duration {
    let millis = std::env::var("TRACKLY_CAPTURE_INTERVAL_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(60_000);
    std::time::Duration::from_millis(millis)
}

#[cfg(target_os = "windows")]
fn system_idle_seconds() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };

    let result = unsafe { GetLastInputInfo(&mut info) };
    if result == 0 {
        return None;
    }

    let now = unsafe { GetTickCount() };
    Some(now.saturating_sub(info.dwTime) as u64 / 1_000)
}

#[cfg(not(target_os = "windows"))]
fn system_idle_seconds() -> Option<u64> {
    None
}

fn mime_for_path(path: &str) -> &'static str {
    if path.ends_with(".svg") {
        "image/svg+xml"
    } else if path.ends_with(".png") {
        "image/png"
    } else {
        "image/jpeg"
    }
}

fn to_data_url(path: &str, bytes: &[u8]) -> String {
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    format!("data:{};base64,{}", mime_for_path(path), encoded)
}

fn finalize_session_artifact(
    session: &RecorderSession,
    session_root: &Path,
    workspace_root: &Path,
    stop_ts: i64,
    admin_public_key: &str,
) -> Result<ExportRecord, String> {
    let captured = load_capture_manifest_entries(&session_root.join("screenshots"))?;
    let (manifest_screenshots, shots): (Vec<_>, Vec<_>) = if captured.is_empty() {
        let screenshots = vec![crate::types::ManifestScreenshot {
            file: "screenshots/capture-0001.svg".into(),
            captured_at: iso_from_ts(stop_ts),
        }];
        let manifest = build_manifest(session, stop_ts, screenshots.clone());
        (screenshots, build_sample_screenshots(&manifest))
    } else {
        captured
            .into_iter()
            .map(|(shot, bytes)| ((shot.clone()), (PathBuf::from(&shot.file), bytes)))
            .unzip()
    };
    let manifest = build_manifest(session, stop_ts, manifest_screenshots);
    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|error| format!("manifest json: {error}"))?;
    write_session_preview(workspace_root, &manifest, &shots)?;
    let export_path = write_encrypted_export(workspace_root, &manifest, &shots, admin_public_key)?;
    Ok(ExportRecord {
        session_id: manifest.session_id.clone(),
        status: "local".into(),
        remote_path: None,
        export_path: export_path.to_string_lossy().to_string(),
        manifest_json,
    })
}

fn persist_runtime_state(state: &CommandState, workspace_root: &Path) -> Result<(), String> {
    let guard = state.inner.lock().unwrap();
    let active_state_path = active_session_state_path(workspace_root);

    let Some(session) = guard.current_session.clone() else {
        if active_state_path.exists() {
            std::fs::remove_file(&active_state_path)
                .map_err(|error| format!("remove active session state: {error}"))?;
        }
        return Ok(());
    };

    let payload = PersistedRuntimeSession {
        current_session: session,
        session_root: guard
            .session_root
            .as_ref()
            .map(|path| path.to_string_lossy().to_string()),
    };
    drop(guard);

    if let Some(parent) = active_state_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("create runtime dir: {error}"))?;
    }
    let bytes = serde_json::to_vec_pretty(&payload)
        .map_err(|error| format!("serialize active session state: {error}"))?;
    std::fs::write(&active_state_path, bytes)
        .map_err(|error| format!("write active session state: {error}"))?;
    Ok(())
}

fn restore_runtime_state_if_needed(
    state: &CommandState,
    workspace_root: &Path,
) -> Result<(), String> {
    {
        let guard = state.inner.lock().unwrap();
        if guard.current_session.is_some() {
            return Ok(());
        }
    }

    let active_state_path = active_session_state_path(workspace_root);
    if !active_state_path.exists() {
        return Ok(());
    }

    let bytes = std::fs::read(&active_state_path)
        .map_err(|error| format!("read active session state: {error}"))?;
    let persisted: PersistedRuntimeSession = serde_json::from_slice(&bytes)
        .map_err(|error| format!("decode active session state: {error}"))?;
    let mut persisted_session = persisted.current_session;
    let mut should_rewrite_state = false;
    if persisted_session.is_recording() {
        let snapshot = persisted_session.snapshot(now_ts());
        if snapshot.recording_seconds >= MAX_DAILY_RECORDING_SECONDS {
            persisted_session.pause_for_daily_limit(now_ts(), MAX_DAILY_RECORDING_SECONDS);
            should_rewrite_state = true;
        }
    } else if persisted_session.clamp_recording_seconds(MAX_DAILY_RECORDING_SECONDS) {
        should_rewrite_state = true;
    }

    let session_root = persisted
        .session_root
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| session_dir(workspace_root, persisted_session.session_id()));
    let screenshots_dir = session_root.join("screenshots");
    let worker = CaptureWorker::start(screenshots_dir, capture_interval())?;
    if persisted_session.is_paused() {
        worker.pause();
    }

    let mut guard = state.inner.lock().unwrap();
    if guard.current_session.is_none() {
        guard.current_session = Some(persisted_session);
        guard.capture_worker = Some(worker);
        guard.session_root = Some(session_root);
        guard.last_policy_check_ts = Some(now_ts());
    } else {
        worker.stop()?;
    }
    drop(guard);
    if should_rewrite_state {
        persist_runtime_state(state, workspace_root)?;
    }
    Ok(())
}

pub fn sync_runtime_policy(state: &CommandState, workspace_root: &Path) -> Result<(), String> {
    sync_runtime_policy_with(state, workspace_root, now_ts(), system_idle_seconds())
}

fn sync_runtime_policy_with(
    state: &CommandState,
    workspace_root: &Path,
    now: i64,
    idle_seconds: Option<u64>,
) -> Result<(), String> {
    restore_runtime_state_if_needed(state, workspace_root)?;

    let mut should_persist = false;
    let mut guard = state.inner.lock().unwrap();
    let previous_check = guard.last_policy_check_ts.replace(now);
    let Some(session) = guard.current_session.as_mut() else {
        return Ok(());
    };

    if !session.is_recording() {
        return Ok(());
    }

    let snapshot = session.snapshot(now);
    let reached_daily_limit = snapshot.recording_seconds >= MAX_DAILY_RECORDING_SECONDS;
    let reached_idle_timeout = idle_seconds.unwrap_or(0) >= IDLE_TIMEOUT_SECONDS;
    let saw_sleep_gap = previous_check
        .map(|previous| now.saturating_sub(previous) >= SLEEP_GAP_SECONDS)
        .unwrap_or(false);

    if reached_daily_limit {
        session.pause_for_daily_limit(now, MAX_DAILY_RECORDING_SECONDS);
        if let Some(worker) = guard.capture_worker.as_ref() {
            worker.pause();
        }
        should_persist = true;
    } else if reached_idle_timeout || saw_sleep_gap {
        session.pause(now);
        if let Some(worker) = guard.capture_worker.as_ref() {
            worker.pause();
        }
        should_persist = true;
    }

    drop(guard);
    if should_persist {
        persist_runtime_state(state, workspace_root)?;
    }

    Ok(())
}

pub fn rollover_if_needed(
    state: &CommandState,
    workspace_root: &Path,
    admin_public_key: &str,
) -> Result<(), String> {
    restore_runtime_state_if_needed(state, workspace_root)?;
    let mut guard = state.inner.lock().unwrap();
    let now = now_ts();
    let Some(session) = guard.current_session.as_ref() else {
        return Ok(());
    };
    let session_date = local_date(session.started_at_ts());
    let current_date = local_date(now);
    if session_date >= current_date {
        return Ok(());
    }

    let boundary_ts = start_of_local_day_ts(current_date);
    let carry_paused = session.is_paused();
    let carry_recording = session.is_recording();

    if let Some(worker) = guard.capture_worker.take() {
        worker.stop()?;
    }

    let mut completed_session = guard
        .current_session
        .take()
        .ok_or("no active session available for daily rollover")?;
    completed_session.stop(boundary_ts);
    let completed_root = guard
        .session_root
        .take()
        .unwrap_or_else(|| session_dir(workspace_root, completed_session.session_id()));
    let completed_record = finalize_session_artifact(
        &completed_session,
        &completed_root,
        workspace_root,
        boundary_ts,
        admin_public_key,
    )?;
    guard.exports.insert(0, completed_record);

    let new_session_id = format!("session-{boundary_ts}");
    let mut next_session = RecorderSession::new(&new_session_id, boundary_ts);
    let next_root = session_dir(workspace_root, &new_session_id);
    let next_shots = screenshots_dir(workspace_root, &new_session_id);
    let next_worker = CaptureWorker::start(next_shots, capture_interval())?;
    if carry_paused && !carry_recording {
        next_session.pause(boundary_ts);
        next_worker.pause();
    }
    guard.current_session = Some(next_session);
    guard.capture_worker = Some(next_worker);
    guard.session_root = Some(next_root);
    drop(guard);
    persist_runtime_state(state, workspace_root)?;
    Ok(())
}

pub fn current_snapshot(state: &CommandState) -> CommandSnapshot {
    if let Some(workspace_root) = state.workspace_root() {
        let _ = restore_runtime_state_if_needed(state, workspace_root);
    }
    let guard = state.inner.lock().unwrap();
    if let Some(session) = &guard.current_session {
        let snapshot = session.snapshot(now_ts());
        CommandSnapshot {
            session_id: Some(snapshot.session_id),
            recording_seconds: snapshot.recording_seconds,
            paused_seconds: snapshot.paused_seconds,
            status: snapshot.status,
        }
    } else {
        CommandSnapshot {
            session_id: None,
            recording_seconds: 0,
            paused_seconds: 0,
            status: "ready".into(),
        }
    }
}

pub fn start_or_resume(
    state: &CommandState,
    workspace_root: &Path,
) -> Result<CommandSnapshot, String> {
    sync_runtime_policy(state, workspace_root)?;
    let mut guard = state.inner.lock().unwrap();
    let now = now_ts();
    let mut blocked_by_daily_limit = false;
    match guard.current_session.as_mut() {
        Some(session) => {
            if session.snapshot(now).recording_seconds >= MAX_DAILY_RECORDING_SECONDS {
                blocked_by_daily_limit = true;
            } else {
                session.resume(now);
                if let Some(worker) = guard.capture_worker.as_ref() {
                    worker.resume();
                }
            }
        }
        None => {
            let session_id = format!("session-{now}");
            guard.current_session = Some(RecorderSession::new(&session_id, now));
            let screenshots_dir = screenshots_dir(workspace_root, &session_id);
            let worker = CaptureWorker::start(screenshots_dir, capture_interval())?;
            guard.capture_worker = Some(worker);
            guard.session_root = Some(session_dir(workspace_root, &session_id));
            guard.last_policy_check_ts = Some(now);
        }
    }
    drop(guard);
    if blocked_by_daily_limit {
        return Ok(current_snapshot(state));
    }
    persist_runtime_state(state, workspace_root)?;
    Ok(current_snapshot(state))
}

pub fn pause(state: &CommandState, workspace_root: &Path) -> CommandSnapshot {
    let _ = sync_runtime_policy(state, workspace_root);
    let mut guard = state.inner.lock().unwrap();
    if let Some(session) = guard.current_session.as_mut() {
        session.pause(now_ts());
    }
    if let Some(worker) = guard.capture_worker.as_ref() {
        worker.pause();
    }
    drop(guard);
    let _ = persist_runtime_state(state, workspace_root);
    current_snapshot(state)
}

pub fn stop(
    state: &CommandState,
    workspace_root: &Path,
    admin_public_key: &str,
) -> Result<ExportRecord, String> {
    restore_runtime_state_if_needed(state, workspace_root)?;
    let mut guard = state.inner.lock().unwrap();
    let now = now_ts();
    let mut session = guard
        .current_session
        .take()
        .ok_or("no active session to stop")?;
    if let Some(worker) = guard.capture_worker.take() {
        worker.stop()?;
    }
    session.stop(now);
    let session_root = guard
        .session_root
        .take()
        .unwrap_or_else(|| session_dir(workspace_root, session.session_id()));
    let record = finalize_session_artifact(&session, &session_root, workspace_root, now, admin_public_key)?;
    guard.exports.insert(0, record.clone());
    drop(guard);
    persist_runtime_state(state, workspace_root)?;
    Ok(record)
}

pub fn exports(state: &CommandState, workspace_root: &Path) -> Result<Vec<ExportRecord>, String> {
    let mut records = state.inner.lock().unwrap().exports.clone();
    let known_paths: std::collections::HashSet<_> = records
        .iter()
        .map(|record| record.export_path.clone())
        .collect();
    for path in list_exports(workspace_root)? {
        let export_path = path.to_string_lossy().to_string();
        if known_paths.contains(&export_path) {
            continue;
        }
        records.push(ExportRecord {
            session_id: path
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or("unknown")
                .to_string(),
            status: "local".into(),
            remote_path: None,
            export_path,
            manifest_json: "{}".into(),
        });
    }
    Ok(records)
}

pub fn session_previews(workspace_root: &Path) -> Result<Vec<SessionPreviewRecord>, String> {
    let mut previews = Vec::new();
    for preview_dir in list_session_previews(workspace_root)? {
        let (manifest, shots) = read_session_preview(&preview_dir)?;
        let manifest_json = serde_json::to_string_pretty(&manifest)
            .map_err(|error| format!("manifest json: {error}"))?;
        let screenshots = manifest
            .screenshots
            .iter()
            .map(|screenshot| {
                let fallback = sample_screenshot_bytes();
                let data_url = shots
                    .iter()
                    .find(|(path, _)| path == &PathBuf::from(&screenshot.file))
                    .map(|(_, bytes)| to_data_url(&screenshot.file, bytes))
                    .unwrap_or_else(|| to_data_url(&screenshot.file, &fallback));
                PreviewScreenshot {
                    file: screenshot.file.clone(),
                    captured_at: screenshot.captured_at.clone(),
                    data_url,
                }
            })
            .collect();
        let upload_marker = read_upload_marker(&preview_dir);
        previews.push(SessionPreviewRecord {
            session_id: manifest.session_id.clone(),
            status: manifest.status.clone(),
            manifest_json,
            screenshots,
            uploaded: upload_marker.is_some(),
            remote_path: upload_marker.map(|marker| marker.remote_path),
        });
    }
    Ok(previews)
}

/// If a session is active (running or paused, not yet stopped), package a
/// fresh snapshot from it right now: writes a plaintext preview (what the
/// Report Calendar reads) and an encrypted export, and records it as the
/// latest export. A no-op when nothing is currently tracking - there is
/// nothing "current" to package in that case.
fn package_current_progress(
    state: &CommandState,
    workspace_root: &Path,
    admin_public_key: &str,
) -> Result<(), String> {
    restore_runtime_state_if_needed(state, workspace_root)?;
    let now = now_ts();
    let mut guard = state.inner.lock().unwrap();
    if let Some(session) = guard.current_session.clone() {
        let session_root = guard
            .session_root
            .clone()
            .unwrap_or_else(|| session_dir(workspace_root, session.session_id()));
        let fresh_record =
            finalize_session_artifact(&session, &session_root, workspace_root, now, admin_public_key)?;
        guard.exports.insert(0, fresh_record);
    }
    Ok(())
}

/// Refresh today's preview so the Report Calendar shows current progress
/// regardless of Play/Pause state, without waiting for Stop, Upload, or the
/// midnight rollover.
pub fn refresh_today_preview(
    state: &CommandState,
    workspace_root: &Path,
    admin_public_key: &str,
) -> Result<(), String> {
    package_current_progress(state, workspace_root, admin_public_key)
}

/// Upload the current day's package to S3. The button that triggers this is
/// always enabled (manual upload can happen anytime), so this always uploads
/// a package that reflects *current* data rather than a possibly-stale one:
/// if a session is active (running or paused, not yet stopped), a fresh
/// snapshot is packaged from it first. Only when there is no active session
/// at all does this fall back to the latest already-finalized export.
pub fn upload_latest(
    state: &CommandState,
    workspace_root: &Path,
    admin_public_key: &str,
    config: &S3UploadConfig,
) -> Result<ExportRecord, String> {
    package_current_progress(state, workspace_root, admin_public_key)?;

    let mut guard = state.inner.lock().unwrap();
    let record = guard
        .exports
        .first_mut()
        .ok_or("Nothing to upload yet - start tracking first.")?;
    let manifest: SessionManifest = serde_json::from_str(&record.manifest_json)
        .map_err(|error| format!("manifest json: {error}"))?;
    let outcome = upload_export(config, Path::new(&record.export_path), &manifest)?;
    record.status = "uploaded".into();
    record.remote_path = Some(outcome.remote_path.clone());
    let session_id = record.session_id.clone();
    let result = record.clone();
    drop(guard);
    write_upload_marker(
        &session_dir(workspace_root, &session_id),
        &outcome.remote_path,
        now_ts(),
    )?;
    persist_runtime_state(state, workspace_root)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_policy_pauses_recording_after_three_minutes_of_idle() {
        let state = CommandState::new();
        let root = std::env::temp_dir().join("trackly-command-state-idle-test");
        let _ = std::fs::remove_dir_all(&root);
        std::env::set_var("TRACKLY_CAPTURE_INTERVAL_MS", "10");

        let snapshot = start_or_resume(&state, &root).unwrap();
        assert_eq!(snapshot.status, "recording");

        sync_runtime_policy_with(&state, &root, now_ts() + 181, Some(181)).unwrap();

        let paused = current_snapshot(&state);
        assert_eq!(paused.status, "paused");
        std::env::remove_var("TRACKLY_CAPTURE_INTERVAL_MS");
    }

    #[test]
    fn runtime_policy_pauses_recording_after_large_check_gap() {
        let state = CommandState::new();
        let root = std::env::temp_dir().join("trackly-command-state-sleep-gap-test");
        let _ = std::fs::remove_dir_all(&root);
        std::env::set_var("TRACKLY_CAPTURE_INTERVAL_MS", "10");

        let snapshot = start_or_resume(&state, &root).unwrap();
        assert_eq!(snapshot.status, "recording");

        sync_runtime_policy_with(&state, &root, now_ts(), Some(0)).unwrap();
        sync_runtime_policy_with(&state, &root, now_ts() + 20, Some(0)).unwrap();

        let paused = current_snapshot(&state);
        assert_eq!(paused.status, "paused");
        std::env::remove_var("TRACKLY_CAPTURE_INTERVAL_MS");
    }

    #[test]
    fn stop_creates_export_record_and_resets_runtime() {
        let state = CommandState::new();
        let (_private_key, public_key) = crate::crypto::generate_keypair().unwrap();
        let root = std::env::temp_dir().join("trackly-command-state-test");
        let _ = std::fs::remove_dir_all(&root);
        std::env::set_var("TRACKLY_CAPTURE_INTERVAL_MS", "10");

        let snapshot = start_or_resume(&state, &root).unwrap();
        assert_eq!(snapshot.status, "recording");

        let export = stop(&state, &root, &public_key).unwrap();
        assert_eq!(export.status, "local");
        assert!(std::fs::metadata(&export.export_path).is_ok());
        assert_eq!(current_snapshot(&state).status, "ready");
        std::env::remove_var("TRACKLY_CAPTURE_INTERVAL_MS");
    }

    #[test]
    fn refresh_today_preview_writes_a_preview_without_stopping_the_session() {
        let state = CommandState::new();
        let (_private_key, public_key) = crate::crypto::generate_keypair().unwrap();
        let root = std::env::temp_dir().join("trackly-command-state-refresh-preview-test");
        let _ = std::fs::remove_dir_all(&root);
        std::env::set_var("TRACKLY_CAPTURE_INTERVAL_MS", "10");

        let started = start_or_resume(&state, &root).unwrap();
        assert_eq!(started.status, "recording");

        // Pausing alone must not be required for today's preview to show up -
        // the Report Calendar should reflect progress regardless of Play/Pause.
        let paused = pause(&state, &root);
        assert_eq!(paused.status, "paused");

        refresh_today_preview(&state, &root, &public_key).unwrap();

        let previews = session_previews(&root).unwrap();
        assert!(!previews.is_empty());
        // Non-destructive: the session is still there, still paused, not consumed.
        assert_eq!(current_snapshot(&state).status, "paused");
        std::env::remove_var("TRACKLY_CAPTURE_INTERVAL_MS");
    }

    #[test]
    fn upload_latest_persists_an_upload_marker_that_survives_restart() {
        let state = CommandState::new();
        let (_private_key, public_key) = crate::crypto::generate_keypair().unwrap();
        let root = std::env::temp_dir().join("trackly-command-state-upload-marker-test");
        let _ = std::fs::remove_dir_all(&root);
        std::env::set_var("TRACKLY_CAPTURE_INTERVAL_MS", "10");

        let started = start_or_resume(&state, &root).unwrap();
        assert_eq!(started.status, "recording");

        let mut server = mockito::Server::new();
        let mock = server
            .mock("PUT", mockito::Matcher::Regex(r"^/trackly-bucket/.*".to_string()))
            .with_status(200)
            .create();
        let config = S3UploadConfig {
            endpoint: server.url(),
            region: "sin1".into(),
            bucket: "trackly-bucket".into(),
            access_key: "test-access-key".into(),
            secret_key: "test-secret-key".into(),
        };

        let record = upload_latest(&state, &root, &public_key, &config).unwrap();
        assert_eq!(record.status, "uploaded");
        mock.assert();

        // A restart only ever calls session_previews(&root) fresh, with no
        // in-memory CommandState to fall back on - the marker must be on disk.
        let previews = session_previews(&root).unwrap();
        assert_eq!(previews.len(), 1);
        assert!(previews[0].uploaded);
        assert_eq!(previews[0].remote_path.as_deref(), record.remote_path.as_deref());

        std::env::remove_var("TRACKLY_CAPTURE_INTERVAL_MS");
    }

    #[test]
    fn rollover_if_needed_closes_previous_day_and_starts_new_daily_session() {
        let state = CommandState::new();
        let (_private_key, public_key) = crate::crypto::generate_keypair().unwrap();
        let root = std::env::temp_dir().join("trackly-command-state-rollover-test");
        let _ = std::fs::remove_dir_all(&root);

        let previous_day = local_date(now_ts() - 86_400);
        let previous_start_ts = start_of_local_day_ts(previous_day) + 60;
        let current_day = local_date(now_ts());
        let rollover_ts = start_of_local_day_ts(current_day);

        let mut guard = state.inner.lock().unwrap();
        let session_id = format!("session-{previous_start_ts}");
        guard.current_session = Some(RecorderSession::new(&session_id, previous_start_ts));
        guard.capture_worker = Some(CaptureWorker::start_for_test(
            screenshots_dir(&root, &session_id),
            std::time::Duration::from_millis(20),
            crate::capture::FakeScreenshotSource::new(vec![b"capture".to_vec()]),
        ));
        guard.session_root = Some(session_dir(&root, &session_id));
        drop(guard);

        rollover_if_needed(&state, &root, &public_key).unwrap();

        let snapshot = current_snapshot(&state);
        let current_session_id = snapshot.session_id.expect("new session id after rollover");
        let current_session_ts = current_session_id
            .trim_start_matches("session-")
            .parse::<i64>()
            .unwrap();
        assert_eq!(local_date(current_session_ts), current_day);
        assert_eq!(snapshot.recording_seconds, 0);
        assert_eq!(snapshot.status, "recording");
        let exports = exports(&state, &root).unwrap();
        assert!(!exports.is_empty());
        assert!(exports[0].manifest_json.contains(&iso_from_ts(rollover_ts)));
    }

    #[test]
    fn rollover_resets_daily_limit_for_a_new_local_day() {
        let state = CommandState::new();
        let (_private_key, public_key) = crate::crypto::generate_keypair().unwrap();
        let root = std::env::temp_dir().join("trackly-command-state-daily-limit-rollover-test");
        let _ = std::fs::remove_dir_all(&root);

        let previous_day = local_date(now_ts() - 86_400);
        let previous_start_ts = start_of_local_day_ts(previous_day) + 60;

        let mut guard = state.inner.lock().unwrap();
        let session_id = format!("session-{previous_start_ts}");
        let mut session = RecorderSession::new(&session_id, previous_start_ts);
        session.pause_for_daily_limit(previous_start_ts + MAX_DAILY_RECORDING_SECONDS, MAX_DAILY_RECORDING_SECONDS);
        guard.current_session = Some(session);
        guard.capture_worker = Some(CaptureWorker::start_for_test(
            screenshots_dir(&root, &session_id),
            std::time::Duration::from_millis(20),
            crate::capture::FakeScreenshotSource::new(vec![b"capture".to_vec()]),
        ));
        guard.session_root = Some(session_dir(&root, &session_id));
        drop(guard);

        rollover_if_needed(&state, &root, &public_key).unwrap();

        let rolled_over = current_snapshot(&state);
        assert_eq!(rolled_over.recording_seconds, 0);
        assert_eq!(rolled_over.status, "paused");

        let resumed = start_or_resume(&state, &root).unwrap();
        assert_eq!(resumed.recording_seconds, 0);
        assert_eq!(resumed.status, "recording");
        assert_ne!(resumed.session_id, Some(session_id));
    }

    #[test]
    fn start_or_resume_restores_active_session_after_process_restart() {
        let root = std::env::temp_dir().join("trackly-command-state-restore-test");
        let _ = std::fs::remove_dir_all(&root);
        std::env::set_var("TRACKLY_CAPTURE_INTERVAL_MS", "1000");

        let first_state = CommandState::new();
        let first_snapshot = start_or_resume(&first_state, &root).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1_100));

        let restarted_state = CommandState::new();
        let restored_snapshot = start_or_resume(&restarted_state, &root).unwrap();

        assert_eq!(restored_snapshot.session_id, first_snapshot.session_id);
        assert!(restored_snapshot.recording_seconds >= 1);
        std::env::remove_var("TRACKLY_CAPTURE_INTERVAL_MS");
    }
}
