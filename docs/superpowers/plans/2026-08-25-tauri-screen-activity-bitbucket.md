# Tauri Screen Activity + Bitbucket Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the current attendance tracker flow with a screen-activity-only session recorder that captures periodic screenshots plus status metadata, writes one admin-encrypted `.zip.age` export locally, and uploads that same export to Bitbucket.

**Architecture:** Keep the existing `attendance` handoff shape: record local state in `session/`, materialize the final report once, write the encrypted artifact into `exports/`, and upload the exact exported file without re-encrypting or regenerating it. Adapt the Rust tracker/session flow for explicit play/pause, and reserve decrypt capability for the future admin website while exposing a safe local developer preview path.

**Tech Stack:** Tauri 2, Rust, React, TypeScript, `tracker-core`, `age`, Bitbucket HTTP API

**Spec:** `D:/project/internal/trackly/docs/superpowers/specs/2026-08-25-tauri-screen-activity-bitbucket-design.md`

## Global Constraints

- `D:\project\gothru\attendance` is reference-only and must not be modified.
- Match the existing `attendance` export/sync flow shape: `session/` capture -> single compute/materialize pass -> encrypted file in `exports/` -> upload existing file.
- Track only screenshots and session status metadata in v1.
- Do not add private-key decryption capability to the desktop app.
- Encrypt with admin public key only; uploaded artifacts must not be decryptable by the app build path.
- Upload only `.zip.age` artifacts to Bitbucket; never upload plaintext debug files.
- Keep local encrypted exports for retry/manual resend.
- Developer preview must be gated to debug or explicit dev mode only.

---

### Task 1: Create admin-public-key encryption module in the new project

**Files:**
- Create/Modify: `src-tauri/src/crypto.rs`
- Create/Modify: `src-tauri/src/pack.rs`
- Test: `src-tauri/src/pack.rs`

**Interfaces:**
- Consumes: existing `pack_encrypted(summary, shots, recipient, out_path)` and decrypt helpers
- Produces:
  - `pub fn pack_encrypted_for_admin(summary: &DaySummary, shots: &[Screenshot], admin_public_key: &str, out_path: &Path) -> Result<(), String>`
  - `pub fn unpack_encrypted_with_private_key(data: &[u8], private_key: &str) -> Result<(DaySummary, Vec<Screenshot>), String>`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn pack_encrypted_for_admin_requires_matching_private_key() {
    let (private_key, public_key) = crate::crypto::generate_keypair();
    let out = tempfile::tempdir().unwrap().path().join("tracking.zip.age");
    pack_encrypted_for_admin(&summary(), &[], &public_key, &out).unwrap();
    let bytes = std::fs::read(out).unwrap();
    let (got_summary, _shots) = unpack_encrypted_with_private_key(&bytes, &private_key).unwrap();
    assert_eq!(got_summary.date, summary().date);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p tracker-core pack_encrypted_for_admin_requires_matching_private_key -- --exact`
Expected: FAIL because `pack_encrypted_for_admin` and/or `unpack_encrypted_with_private_key` do not exist yet.

- [ ] **Step 3: Write minimal implementation**

```rust
pub fn pack_encrypted_for_admin(
    summary: &DaySummary,
    shots: &[Screenshot],
    admin_public_key: &str,
    out_path: &Path,
) -> Result<(), String> {
    pack_encrypted(summary, shots, admin_public_key, out_path).map_err(|e| e.to_string())
}

pub fn unpack_encrypted_with_private_key(
    data: &[u8],
    private_key: &str,
) -> Result<(DaySummary, Vec<Screenshot>), String> {
    unpack_encrypted(data, private_key).map_err(|e| e.to_string())
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p tracker-core pack_encrypted_for_admin_requires_matching_private_key -- --exact`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/tracker-core/src/crypto.rs crates/tracker-core/src/pack.rs crates/tracker-core/src/appkey.rs
git commit -m "feat: add admin-key report encryption helpers"
```

### Task 2: Add session manifest and package it with screenshots in the new project

**Files:**
- Create/Modify: `src-tauri/src/types.rs`
- Create/Modify: `src-tauri/src/pack.rs`
- Create/Modify: `src-tauri/src/tracking.rs`
- Test: `src-tauri/src/pack.rs`

**Interfaces:**
- Consumes: screenshot bytes from `session/screenshots`, session status timestamps from tracker state
- Produces:
  - `SessionManifest`
  - `pub fn build_session_manifest(...) -> SessionManifest`
  - zip payload containing `manifest.json` and `screenshots/*`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn packed_report_contains_manifest_json() {
    let manifest = SessionManifest::example();
    let out = tempfile::tempdir().unwrap().path().join("tracking.zip.age");
    pack_session_artifact(&manifest, &[], "age1examplepublickey", &out).unwrap();
    let encrypted = std::fs::read(out).unwrap();
    let zip_bytes = crate::crypto::decrypt(&encrypted, "AGE-SECRET-KEY-EXAMPLE").unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).unwrap();
    assert!(zip.by_name("manifest.json").is_ok());
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p tracker-core packed_report_contains_manifest_json -- --exact`
Expected: FAIL because `SessionManifest` and `pack_session_artifact` do not exist yet.

- [ ] **Step 3: Write minimal implementation**

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionManifest {
    pub schema_version: i32,
    pub session_id: String,
    pub started_at: String,
    pub ended_at: String,
    pub recording_seconds: i64,
    pub paused_seconds: i64,
    pub status_events: Vec<SessionStatusEvent>,
    pub screenshots: Vec<ManifestScreenshot>,
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p tracker-core packed_report_contains_manifest_json -- --exact`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/tracker-core/src/types.rs crates/tracker-core/src/pack.rs src-tauri/src/tracking.rs
git commit -m "feat: add session manifest report packaging"
```

### Task 3: Build explicit play/pause session flow in the new project

**Files:**
- Create/Modify: `src-tauri/src/tracking.rs`
- Create/Modify: `src-tauri/src/commands.rs`
- Test: `src-tauri/src/tracking.rs`

**Interfaces:**
- Consumes: Tauri commands from the UI
- Produces:
  - `start_recording`, `pause_recording`, `resume_recording`, `stop_recording`
  - `RecorderStatusSnapshot { running, paused, session_start_ts, recording_seconds, paused_seconds, ... }`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn paused_session_does_not_accumulate_recording_seconds() {
    let mut tracker = Tracker::for_test();
    tracker.start_test_session(1_000);
    tracker.advance_test_clock(60);
    tracker.pause_test_session(1_060);
    tracker.advance_test_clock(120);
    let snapshot = tracker.snapshot();
    assert_eq!(snapshot.recording_seconds, 60);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p attendance-tauri paused_session_does_not_accumulate_recording_seconds -- --exact`
Expected: FAIL because the current tracker does not model play/pause session timing this way.

- [ ] **Step 3: Write minimal implementation**

```rust
pub enum RecordingState {
    Idle,
    Recording,
    Paused,
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p attendance-tauri paused_session_does_not_accumulate_recording_seconds -- --exact`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/tracking.rs src-tauri/src/commands.rs
git commit -m "feat: add play pause session tracking flow"
```

### Task 4: Keep the `session/ -> exports/` handoff and write one local encrypted export per completed session

**Files:**
- Create/Modify: `src-tauri/src/commands.rs`
- Create/Modify: `src-tauri/src/tracking.rs`
- Test: `src-tauri/src/commands.rs`

**Interfaces:**
- Consumes: session manifest + screenshots from local workspace
- Produces:
  - `compute_session_report(app: &AppHandle) -> Result<(SessionManifest, Vec<Screenshot>, String), String>`
  - `write_encrypted_session_zip(app: &AppHandle, manifest: &SessionManifest, shots: &[Screenshot], date: &str) -> Result<String, String>`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn write_encrypted_session_zip_writes_into_exports_directory() {
    let app = test_app_handle();
    let manifest = SessionManifest::example();
    let path = write_encrypted_session_zip(&app, &manifest, &[], "2026-08-25").unwrap();
    assert!(path.contains("exports"));
    assert!(path.ends_with(".zip.age"));
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p attendance-tauri write_encrypted_session_zip_writes_into_exports_directory -- --exact`
Expected: FAIL because the new helper does not exist yet.

- [ ] **Step 3: Write minimal implementation**

```rust
fn write_encrypted_session_zip(
    app: &AppHandle,
    manifest: &SessionManifest,
    shots: &[tracker_core::pack::Screenshot],
    date: &str,
) -> Result<String, String> {
    let out_dir = crate::identity::workspace_dir(&data_dir(app)).join("exports");
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let out_path = out_dir.join(format!("tracking-{date}-{}.zip.age", manifest.session_id));
    tracker_core::pack::pack_session_artifact(manifest, shots, &load_admin_public_key(app)?, &out_path)?;
    Ok(out_path.to_string_lossy().to_string())
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p attendance-tauri write_encrypted_session_zip_writes_into_exports_directory -- --exact`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/tracking.rs
git commit -m "feat: write encrypted session exports locally"
```

### Task 5: Add Bitbucket artifact upload using the exported file as source of truth

**Files:**
- Create/Modify: `src-tauri/src/api.rs`
- Create/Modify: `src-tauri/src/commands.rs`
- Create/Modify: `src-tauri/src/settings.rs`
- Test: `src-tauri/src/api.rs`

**Interfaces:**
- Consumes: local exported `.zip.age` path and session manifest metadata
- Produces:
  - `BitbucketUploadSettings`
  - `pub fn upload_report(settings: &mut AppSettings, zip_path: &str, manifest: &SessionManifest) -> Result<SyncOutcome, String>`
  - remote path format `reports/<employee_id>/<date>/<filename>.zip.age`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn object_path_uses_employee_and_date_structure() {
    let path = object_path("emp-123", "2026-08-25", "tracking.zip.age");
    assert_eq!(path, "reports/emp-123/2026-08-25/tracking.zip.age");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p attendance-tauri object_path_uses_employee_and_date_structure -- --exact`
Expected: FAIL because the Bitbucket path builder does not exist yet.

- [ ] **Step 3: Write minimal implementation**

```rust
pub fn object_path(employee_id: &str, date: &str, filename: &str) -> String {
    format!("reports/{employee_id}/{date}/{filename}")
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p attendance-tauri object_path_uses_employee_and_date_structure -- --exact`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/api.rs src-tauri/src/commands.rs src-tauri/src/settings.rs
git commit -m "feat: add bitbucket report upload flow"
```

### Task 6: Add upload retry for existing exports without recomputing the report

**Files:**
- Create/Modify: `src-tauri/src/commands.rs`
- Create/Modify: `src-tauri/src/api.rs`
- Test: `src-tauri/src/commands.rs`

**Interfaces:**
- Consumes: existing `.zip.age` file in `exports/`
- Produces:
  - `retry_upload_report(app: AppHandle, path: String) -> Result<SyncOutcome, String>`
  - file safety check restricting retry input to the `exports/` directory

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn retry_upload_rejects_paths_outside_exports() {
    let app = test_app_handle();
    let result = retry_upload_report(app, "C:\\temp\\tracking.zip.age".into());
    assert!(result.is_err());
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p attendance-tauri retry_upload_rejects_paths_outside_exports -- --exact`
Expected: FAIL because `retry_upload_report` does not exist yet.

- [ ] **Step 3: Write minimal implementation**

```rust
pub async fn retry_upload_report(app: AppHandle, path: String) -> Result<crate::api::SyncOutcome, String> {
    let manifest = read_manifest_for_export(&app, &path)?;
    let mut settings = settings_io(&app);
    crate::api::upload_report(&mut settings, &path, &manifest)
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p attendance-tauri retry_upload_rejects_paths_outside_exports -- --exact`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/api.rs
git commit -m "feat: add report upload retry from exports"
```

### Task 7: Add recorder UI with timer-in-title and play/pause controls

**Files:**
- Create/Modify: `src/components/AgentScreen.tsx`
- Create/Modify: `src/lib/api.ts`
- Create/Modify: `src/lib/report-window.ts`
- Test: `src/components/AgentScreen.tsx`

**Interfaces:**
- Consumes: Tauri commands `start_recording`, `pause_recording`, `resume_recording`, `stop_recording`, `get_status`, `set_window_timer_label`
- Produces: recorder UI showing session timer, status badge, play/pause/stop controls, and upload status

- [ ] **Step 1: Write the failing test**

```tsx
it("shows Pause while recording and Play while paused", async () => {
  render(<AgentScreen />);
  expect(await screen.findByRole("button", { name: /pause/i })).toBeInTheDocument();
});
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- AgentScreen`
Expected: FAIL because the current UI does not expose the new play/pause flow.

- [ ] **Step 3: Write minimal implementation**

```tsx
{status.running && !status.paused ? (
  <Button onClick={pauseRecording}>Pause</Button>
) : (
  <Button onClick={resumeOrStartRecording}>Play</Button>
)}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- AgentScreen`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/components/AgentScreen.tsx src/lib/api.ts src/lib/report-window.ts
git commit -m "feat: add recorder play pause UI"
```

### Task 8: Add developer preview gated to debug/dev mode only

**Files:**
- Create/Modify: `src-tauri/src/commands.rs`
- Create/Modify: `src/components/ReportViewer.tsx`
- Create/Modify: `src/lib/api.ts`
- Test: `src/components/ReportViewer.tsx`

**Interfaces:**
- Consumes: local `session/manifest.json` and screenshot files
- Produces:
  - `list_session_preview`
  - `read_session_preview`
  - UI visible only when dev preview is enabled

- [ ] **Step 1: Write the failing test**

```tsx
it("hides developer preview when dev mode is disabled", () => {
  render(<ReportViewer devPreviewEnabled={false} />);
  expect(screen.queryByText(/manifest raw json/i)).not.toBeInTheDocument();
});
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- ReportViewer`
Expected: FAIL because the preview-gated UI does not exist yet.

- [ ] **Step 3: Write minimal implementation**

```tsx
if (!devPreviewEnabled) {
  return null;
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- ReportViewer`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/commands.rs src/components/ReportViewer.tsx src/lib/api.ts
git commit -m "feat: add gated developer preview"
```

### Task 9: Full verification of the new capture/export/upload flow

**Files:**
- Create/Modify: `README.md`
- Create/Modify: `docs/superpowers/tasks/2026-08-25-screen-activity-upload-verification.md`

**Interfaces:**
- Consumes: implemented commands and UI
- Produces: documented verification evidence and operator notes

- [ ] **Step 1: Run Rust tests**

Run: `cargo test`
Expected: PASS across `tracker-core` and Tauri Rust modules touched by the feature.

- [ ] **Step 2: Run frontend tests**

Run: `npm test`
Expected: PASS for the updated recorder and preview UI.

- [ ] **Step 3: Run manual recorder verification**

Run:

```text
1. Start recorder
2. Wait for one screenshot interval
3. Pause recorder
4. Confirm no new screenshots are captured while paused
5. Resume recorder
6. Stop recorder
7. Confirm one `.zip.age` file exists in `exports/`
8. Confirm upload failure leaves the file in place
9. Retry upload from the existing export
```

Expected: all steps succeed.

- [ ] **Step 4: Verify window title timer**

Run:

```text
Observe the native window title and Windows taskbar label during recording and pause states.
```

Expected: title changes between `REC hh:mm:ss` and `PAUSED hh:mm:ss`.

- [ ] **Step 5: Commit**

```bash
git add README.md docs/superpowers/tasks/2026-08-25-screen-activity-upload-verification.md
git commit -m "docs: add screen activity verification notes"
```
