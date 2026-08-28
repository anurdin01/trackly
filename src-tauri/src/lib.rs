pub mod api;
pub mod capture;
pub mod commands;
pub mod crypto;
pub mod desktop;
pub mod pack;
pub mod storage;
pub mod tracking;
pub mod types;
pub mod upload;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Best-effort: picks up CONTABO_S3_* (and any other) vars from a .env
    // file in the project root during local/dev runs. Harmless if absent -
    // a packaged release is expected to get these from the real environment.
    let _ = dotenvy::dotenv();

    tauri::Builder::default()
        .manage(commands::CommandState::new())
        .setup(|app| {
            use tauri::menu::{Menu, MenuItem};
            use tauri::tray::TrayIconBuilder;
            use tauri::Manager;

            let workspace_root = crate::desktop::workspace_root(&app.handle())?;
            app.state::<commands::CommandState>()
                .set_workspace_root(workspace_root);

            let show_timer = MenuItem::with_id(app, "show_timer", "Show Timer", true, None::<&str>)?;
            let show_report = MenuItem::with_id(app, "show_report", "Open Report Panel", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_timer, &show_report, &quit])?;

            crate::desktop::show_or_create_timer_window(&app.handle())?;
            if let Some(timer_window) = app.get_webview_window("timer") {
                let _ =
                    timer_window.set_position(tauri::Position::Logical(tauri::LogicalPosition {
                        x: 24.0,
                        y: 24.0,
                    }));
            }

            let _tray = TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Trackly - READY 00:00")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show_timer" => {
                        let _ = crate::desktop::show_or_create_timer_window(app);
                    }
                    "show_report" => {
                        let _ = crate::desktop::show_or_create_report_panel(app);
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            desktop::current_snapshot,
            desktop::start_or_resume,
            desktop::pause_recording,
            desktop::stop_recording,
            desktop::list_exports,
            desktop::list_session_previews,
            desktop::refresh_today_preview,
            desktop::upload_latest_export,
            desktop::open_report_panel,
            desktop::close_report_panel,
            desktop::hide_timer_window,
            desktop::set_window_timer_label,
        ])
        .run(tauri::generate_context!())
        .expect("error while running trackly tauri app");
}

#[cfg(test)]
mod tests {
    use super::api::object_path;
    use super::commands::{current_snapshot, start_or_resume, stop, CommandState};
    use super::pack::{pack_session_artifact, unpack_session_artifact};
    use super::storage::{
        list_exports, list_session_previews, read_export_manifest, read_session_preview,
        write_encrypted_export, write_session_preview,
    };
    use super::tracking::RecorderSession;
    use super::types::{ManifestScreenshot, SessionManifest, SessionStatusEvent};
    use super::upload::{upload_export, S3UploadConfig};
    use std::path::PathBuf;

    fn sample_manifest() -> SessionManifest {
        SessionManifest {
            schema_version: 1,
            session_id: "session-001".into(),
            employee_id: "emp-123".into(),
            employee_label: "John Doe".into(),
            started_at: "2026-08-25T09:00:00Z".into(),
            ended_at: Some("2026-08-25T10:00:00Z".into()),
            recording_seconds: 3600,
            paused_seconds: 0,
            status: "stopped".into(),
            status_events: vec![
                SessionStatusEvent {
                    event_type: "recording_started".into(),
                    at: "2026-08-25T09:00:00Z".into(),
                },
                SessionStatusEvent {
                    event_type: "stopped".into(),
                    at: "2026-08-25T10:00:00Z".into(),
                },
            ],
            screenshots: vec![ManifestScreenshot {
                file: "screenshots/2026-08-25T09-00-00Z-0001.jpg".into(),
                captured_at: "2026-08-25T09:00:00Z".into(),
            }],
        }
    }

    #[test]
    fn object_path_uses_employee_and_date_structure() {
        let path = object_path("emp-123", "2026-08-25", "tracking.zip.age");
        assert_eq!(path, "reports/emp-123/2026-08-25/tracking.zip.age");
    }

    #[test]
    fn paused_session_does_not_accumulate_recording_seconds() {
        let mut session = RecorderSession::new("session-001", 1_000);
        session.pause(1_060);
        session.resume(1_180);
        session.stop(1_240);

        let snapshot = session.snapshot(1_240);
        assert_eq!(snapshot.recording_seconds, 120);
        assert_eq!(snapshot.paused_seconds, 120);
        assert_eq!(snapshot.status, "stopped");
    }

    #[test]
    fn resumed_session_keeps_accumulated_recording_time() {
        let mut session = RecorderSession::new("session-001", 1_000);
        session.pause(1_120);
        assert_eq!(session.snapshot(1_180).recording_seconds, 120);

        session.resume(1_240);
        assert_eq!(session.snapshot(1_240).recording_seconds, 120);

        let snapshot = session.snapshot(1_300);
        assert_eq!(snapshot.recording_seconds, 180);
        assert_eq!(snapshot.paused_seconds, 120);
        assert_eq!(snapshot.status, "recording");
    }

    #[test]
    fn recording_session_caps_daily_total_at_eight_hours() {
        let mut session = RecorderSession::new("session-001", 1_000);

        session.pause_for_daily_limit(40_000, 8 * 60 * 60);

        let snapshot = session.snapshot(50_000);
        assert_eq!(snapshot.recording_seconds, 8 * 60 * 60);
        assert_eq!(snapshot.status, "paused");
    }

    #[test]
    fn packed_report_contains_manifest_and_screenshots() {
        let manifest = sample_manifest();
        let shots = vec![(
            PathBuf::from("screenshots/2026-08-25T09-00-00Z-0001.jpg"),
            vec![1_u8, 2, 3, 4],
        )];
        let (private_key, public_key) = crate::crypto::generate_keypair().unwrap();

        let encrypted =
            pack_session_artifact(&manifest, &shots, &public_key).expect("artifact should pack");
        let (unpacked_manifest, unpacked_shots) =
            unpack_session_artifact(&encrypted, &private_key).expect("artifact should unpack");

        assert_eq!(unpacked_manifest.session_id, manifest.session_id);
        assert_eq!(unpacked_shots.len(), 1);
        assert_eq!(unpacked_shots[0].0, shots[0].0);
        assert_eq!(unpacked_shots[0].1, shots[0].1);
    }

    #[test]
    fn write_encrypted_export_creates_file_in_exports_directory() {
        let manifest = sample_manifest();
        let shots = vec![(
            PathBuf::from("screenshots/2026-08-25T09-00-00Z-0001.jpg"),
            vec![1_u8, 2, 3, 4],
        )];
        let (private_key, public_key) = crate::crypto::generate_keypair().unwrap();
        let temp = std::env::temp_dir().join("trackly-export-test");
        let _ = std::fs::remove_dir_all(&temp);

        let export_path = write_encrypted_export(&temp, &manifest, &shots, &public_key).unwrap();

        assert!(export_path.ends_with("exports\\tracking-emp-123-2026-08-25-session-001.zip.age"));
        assert!(std::fs::metadata(&export_path).is_ok());

        let bytes = std::fs::read(export_path).unwrap();
        let (unpacked_manifest, _) = unpack_session_artifact(&bytes, &private_key).unwrap();
        assert_eq!(unpacked_manifest.session_id, manifest.session_id);
    }

    #[test]
    fn list_exports_and_read_manifest_return_existing_export_data() {
        let manifest = sample_manifest();
        let shots = vec![(
            PathBuf::from("screenshots/2026-08-25T09-00-00Z-0001.jpg"),
            vec![9_u8, 8, 7],
        )];
        let (private_key, public_key) = crate::crypto::generate_keypair().unwrap();
        let temp = std::env::temp_dir().join("trackly-list-exports-test");
        let _ = std::fs::remove_dir_all(&temp);

        let export_path = write_encrypted_export(&temp, &manifest, &shots, &public_key).unwrap();

        let exports = list_exports(&temp).unwrap();
        assert_eq!(exports.len(), 1);
        assert_eq!(exports[0], export_path);

        let read_manifest = read_export_manifest(&export_path, &private_key).unwrap();
        assert_eq!(read_manifest.employee_id, manifest.employee_id);
        assert_eq!(read_manifest.status, manifest.status);
    }

    #[test]
    fn write_session_preview_creates_plain_manifest_and_screenshot_listing() {
        let mut manifest = sample_manifest();
        manifest.screenshots[0].file = "screenshots/2026-08-25T09-00-00Z-0001.svg".into();
        let shots = vec![(
            PathBuf::from("screenshots/2026-08-25T09-00-00Z-0001.svg"),
            br#"<svg xmlns="http://www.w3.org/2000/svg"></svg>"#.to_vec(),
        )];
        let temp = std::env::temp_dir().join("trackly-session-preview-test");
        let _ = std::fs::remove_dir_all(&temp);

        let preview_dir = write_session_preview(&temp, &manifest, &shots).unwrap();
        let previews = list_session_previews(&temp).unwrap();
        let (preview_manifest, preview_shots) = read_session_preview(&preview_dir).unwrap();

        assert_eq!(previews, vec![preview_dir]);
        assert_eq!(preview_manifest.session_id, manifest.session_id);
        assert_eq!(preview_shots.len(), 1);
        assert_eq!(preview_shots[0].0, shots[0].0);
    }

    #[test]
    fn capture_worker_stops_writing_while_paused_and_resumes_after_play() {
        let temp = std::env::temp_dir().join("trackly-capture-worker-test");
        let _ = std::fs::remove_dir_all(&temp);

        let source = crate::capture::FakeScreenshotSource::new(vec![
            b"capture-1".to_vec(),
            b"capture-2".to_vec(),
            b"capture-3".to_vec(),
        ]);
        let worker = crate::capture::CaptureWorker::start_for_test(
            temp.clone(),
            std::time::Duration::from_millis(20),
            source.clone(),
        );

        std::thread::sleep(std::time::Duration::from_millis(55));
        worker.pause();
        let paused_count = crate::capture::count_capture_files(&temp).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(55));
        let still_paused_count = crate::capture::count_capture_files(&temp).unwrap();
        worker.resume();
        std::thread::sleep(std::time::Duration::from_millis(55));
        worker.stop().unwrap();
        let resumed_count = crate::capture::count_capture_files(&temp).unwrap();

        assert!(paused_count > 0);
        assert_eq!(still_paused_count, paused_count);
        assert!(resumed_count > paused_count);
        assert!(source.capture_count() >= resumed_count as usize);
    }

    #[test]
    fn upload_export_puts_existing_artifact_to_s3_compatible_endpoint() {
        let manifest = sample_manifest();
        let shots = vec![(
            PathBuf::from("screenshots/2026-08-25T09-00-00Z-0001.jpg"),
            vec![9_u8, 8, 7],
        )];
        let (_private_key, public_key) = crate::crypto::generate_keypair().unwrap();
        let temp = std::env::temp_dir().join("trackly-upload-export-test");
        let _ = std::fs::remove_dir_all(&temp);

        let export_path = write_encrypted_export(&temp, &manifest, &shots, &public_key).unwrap();

        let mut server = mockito::Server::new();
        let mock = server
            .mock(
                "PUT",
                "/trackly-bucket/reports/emp-123/2026-08-25/tracking-emp-123-2026-08-25-session-001.zip.age",
            )
            .match_header("authorization", mockito::Matcher::Regex("AWS4-HMAC-SHA256.*".into()))
            .with_status(200)
            .create();

        let result = upload_export(
            &S3UploadConfig {
                endpoint: server.url(),
                region: "sin1".into(),
                bucket: "trackly-bucket".into(),
                access_key: "test-access-key".into(),
                secret_key: "test-secret-key".into(),
            },
            &export_path,
            &manifest,
        )
        .unwrap();

        mock.assert();
        assert_eq!(
            result.remote_path,
            "reports/emp-123/2026-08-25/tracking-emp-123-2026-08-25-session-001.zip.age"
        );
    }

    #[test]
    fn command_state_stop_creates_export_and_returns_to_ready() {
        let state = CommandState::new();
        let (_private_key, public_key) = crate::crypto::generate_keypair().unwrap();
        let root = std::env::temp_dir().join("trackly-command-state-lib-test");
        let _ = std::fs::remove_dir_all(&root);
        std::env::set_var("TRACKLY_CAPTURE_INTERVAL_MS", "10");

        let started = start_or_resume(&state, &root).unwrap();
        assert_eq!(started.status, "recording");

        let export = stop(&state, &root, &public_key).unwrap();
        assert!(export.export_path.ends_with(".zip.age"));
        assert_eq!(current_snapshot(&state).status, "ready");
        std::env::remove_var("TRACKLY_CAPTURE_INTERVAL_MS");
    }
}
