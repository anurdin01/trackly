# Tauri Screen Activity Tracking + Bitbucket Upload Design

**Date:** 2026-08-25  
**Status:** Draft for review  
**Target codebase analyzed:** `D:\project\gothru\attendance`  
**Planned implementation host:** Tauri desktop app

> **Reference-only rule:** `D:\project\gothru\attendance` is an architectural reference only. Do not modify that repository for this work. Reuse its flow and patterns in a separate implementation project.

---

## 1. Purpose

Build a transparent desktop tracker in Tauri that captures:

- periodic screenshots
- session timer
- recording status changes (`recording`, `paused`, `stopped`)
- lightweight metadata for audit and review

The desktop app packages each report as a zip, encrypts it with the **admin public key**, and uploads it to a **private Bitbucket repository via Bitbucket API**.

Official decryption is deferred to a **separate website dashboard**. The desktop app must not require the admin private key.

## 2. Goals

- Track user activity using **screen activity only**
- Show recording duration clearly in the desktop window and Windows taskbar/title area
- Provide **Play** and **Pause** controls for recording
- Produce encrypted artifacts that **only admin can decrypt**
- Upload encrypted artifacts to Bitbucket using repository API calls
- Give developers a safe local way to preview periodic screenshots and metadata without weakening production encryption

## 3. Non-Goals

- No continuous video recording in v1
- No keystroke logging
- No clipboard capture
- No microphone capture
- No private-key decryption inside the desktop app
- No plaintext debug artifact upload to Bitbucket

## 4. Constraints From Existing Attendance Project

The analyzed project already contains relevant building blocks:

- Tauri runtime and Rust command bridge in `src-tauri`
- tracking loop in `src-tauri/src/tracking.rs`
- periodic screenshot capture in `src-tauri/src/capture/screen.rs`
- local packaging and encryption support in `crates/tracker-core`
- earlier design assumptions for encrypted daily reports in
  `docs/superpowers/specs/2026-06-17-employee-activity-tracker-design.md`

Important gap discovered during analysis:

- current encryption path uses an application recipient (`APP_RECIPIENT`), which means the artifact is decryptable by the app build path, not strictly by admin ownership
- the new design must replace that model with **admin-public-key encryption only**

### 4.1 Reference-only boundary

The `attendance` repository is used only to validate flow shape and module boundaries:

- local capture into `session/`
- single materialization pass
- encrypted export written to `exports/`
- remote sync using the already-exported encrypted file

This project must mirror those patterns without editing the source repository itself.

## 5. Recommended Product Shape

### 5.1 User-facing behavior

The Tauri app exposes a small recording window with:

- visible timer
- current status badge
- `Play` button when idle or paused
- `Pause` button when recording
- optional `Stop` action for manual report finalization

The timer must remain visible in the native window title so it also appears in the Windows taskbar button text where supported by the shell window title.

### 5.2 Recording model

Use **periodic screenshots + metadata timeline** instead of video:

- lower CPU and storage cost
- simpler upload and retry behavior
- easier encryption and per-session packaging
- better fit for Bitbucket artifact-style storage

## 6. Proposed Architecture

```text
React UI
  -> Tauri commands/events
Rust session engine
  -> screenshot scheduler
  -> session state machine
  -> local manifest writer
  -> summary/materialization step
  -> zip packer
  -> age encryption with admin public key
  -> exports directory writer
  -> Bitbucket upload client

Developer preview path (debug only)
  -> local preview manifest
  -> local screenshot browser window
```

### 6.1 Main runtime units

1. **Session Controller**
   Owns the recording lifecycle: `idle -> recording -> paused -> stopped -> packaging -> upload`.

2. **Capture Scheduler**
   Takes screenshots on a fixed interval only while the state is `recording`.

3. **Manifest Writer**
   Persists metadata events, timestamps, durations, and screenshot references in a local working folder.

4. **Summary/Materialization Step**
   Mirrors the `attendance` pattern where the app computes the final report payload once, then reuses that same computed result for both local export and remote sync.

5. **Artifact Packer**
   Produces a deterministic zip containing manifest plus screenshots.

6. **Encryption Module**
   Encrypts the zip with the admin public key and produces `.zip.age`.

7. **Exports Writer**
   Writes the encrypted artifact to a stable local `exports/` path first, matching the existing `attendance` habit of treating the local encrypted export as the source of truth for later sync and retry.

8. **Upload Client**
   Pushes the already-written encrypted artifact to Bitbucket through repository content API calls. Upload never rebuilds or re-encrypts the report.

9. **Developer Preview Module**
   Available only in debug or explicit dev mode; reads the local working folder before encryption/upload.

## 7. Session Lifecycle

### 7.1 States

- `idle`
- `recording`
- `paused`
- `stopped`
- `packaging`
- `uploading`
- `uploaded`
- `upload_failed`

### 7.2 Transitions

- `Play` from `idle` starts a new session
- `Pause` from `recording` stops screenshot capture and records a pause event
- `Play` from `paused` resumes the same session and records a resume event
- `Stop` finalizes the current session into an artifact
- app shutdown during `recording` or `paused` must persist recoverable session metadata
- post-stop upload is best-effort, just like `attendance` does a best-effort sync after stop; capture completion must not be marked failed only because the network upload fails

### 7.3 Timer rules

- timer increments only while in `recording`
- paused duration is stored separately
- total session duration and active recording duration must both be representable in the manifest

## 8. Capture Model

### 8.1 Screenshot cadence

Recommended default:

- one screenshot every **30 seconds** while recording

Configurable later:

- 15s, 30s, 60s presets

### 8.2 Captured metadata

Each session manifest stores:

- `session_id`
- `employee_id` or machine/user label
- `started_at`
- `ended_at`
- `recording_seconds`
- `paused_seconds`
- `status_events`
- `screenshot_count`
- screenshot file list with timestamps
- app version
- platform information
- upload attempt history

### 8.3 Explicit exclusions

- no window title capture in v1
- no active app/domain classification in v1
- no OCR in v1

Those can be added later without changing the encrypted artifact concept.

## 9. Artifact Layout

### 9.1 Local working folder

```text
<workspace>/
  session/
    manifest.json
    screenshots/
      2026-08-25T09-00-00Z-0001.jpg
      2026-08-25T09-00-30Z-0002.jpg
  exports/
```

### 9.2 Zip payload

```text
tracking-<employee>-<date>-<session_id>.zip
  manifest.json
  screenshots/
```

### 9.3 Encrypted artifact

```text
exports/tracking-<employee>-<date>-<session_id>.zip.age
```

### 9.4 Alignment with `attendance`

The file system flow should stay parallel to `attendance`:

1. capture raw local data in `session/`
2. compute final summary/manifest once
3. write one encrypted artifact into `exports/`
4. upload that same artifact to the remote backend
5. keep the encrypted local export for retry/manual resend

This is intentionally different from a streaming uploader. The local encrypted export is the handoff boundary.

## 10. Manifest Schema

```json
{
  "schema_version": 1,
  "session_id": "01JABC...",
  "employee_id": "emp-123",
  "employee_label": "John Doe",
  "started_at": "2026-08-25T09:00:00Z",
  "ended_at": "2026-08-25T10:15:00Z",
  "recording_seconds": 3300,
  "paused_seconds": 1200,
  "status": "stopped",
  "status_events": [
    { "type": "recording_started", "at": "2026-08-25T09:00:00Z" },
    { "type": "paused", "at": "2026-08-25T09:20:00Z" },
    { "type": "resumed", "at": "2026-08-25T09:40:00Z" },
    { "type": "stopped", "at": "2026-08-25T10:15:00Z" }
  ],
  "screenshots": [
    {
      "file": "screenshots/2026-08-25T09-00-00Z-0001.jpg",
      "captured_at": "2026-08-25T09:00:00Z"
    }
  ],
  "app": {
    "name": "attendance-desktop",
    "version": "1.0.0"
  },
  "platform": {
    "os": "windows",
    "arch": "x86_64"
  },
  "upload": {
    "provider": "bitbucket",
    "repo": "workspace/repo",
    "path": "reports/emp-123/2026-08-25/tracking-emp-123-2026-08-25-01JABC.zip.age",
    "attempts": 1,
    "last_attempt_at": "2026-08-25T10:15:10Z"
  }
}
```

## 11. Encryption Design

### 11.1 Requirement

Only admin must be able to decrypt the artifact.

### 11.2 Recommended method

Use **age** asymmetric encryption:

- app stores only the **admin public key**
- website dashboard stores or loads the **admin private key**
- desktop app never embeds or derives the private key

### 11.3 Key handling rules

- public key lives in desktop config or secure remote config
- private key is not present in the desktop codebase
- key rotation should be supported by versioning the recipient id in config

### 11.4 Security consequence

Developer preview must read from **pre-encryption local working data** and never from decrypting the `.zip.age` artifact with a hidden app key.

## 12. Bitbucket Upload Design

### 12.1 Selected path

Use **Bitbucket API to write encrypted files into a private repository path**.

Recommended remote layout:

```text
reports/<employee_id>/<yyyy-mm-dd>/<artifact-name>.zip.age
```

### 12.2 Upload flow

This must mirror the existing `attendance` flow shape:

1. finish or stop the session
2. compute the final report payload in a single pass
3. create the encrypted `.zip.age` artifact in local `exports/`
4. read that artifact back from disk
5. upload the exact same bytes to Bitbucket
6. store remote path / commit metadata locally

The remote upload step must not generate a second report or second encryption pass.

### 12.3 Authentication options

Preferred:

- Bitbucket app password for a dedicated service account with repo write access

Alternative:

- OAuth if multi-user sign-in is required later

### 12.4 Retry rules

- if upload fails, keep encrypted artifact locally
- mark manifest or sidecar sync state with `upload_failed`
- allow manual retry from UI
- do not regenerate screenshots solely for retry
- retry must reuse the file already present in `exports/`

### 12.5 Remote path convention

To stay conceptually aligned with `attendance`'s server-side storage path convention `<employee_code>/<date>/<filename>`, the Bitbucket path should follow:

```text
reports/<employee_id>/<yyyy-mm-dd>/<filename>.zip.age
```

That keeps remote browsing and future admin lookup predictable.

## 13. Developer Preview Strategy

### 13.1 Purpose

Developers need to inspect periodic screenshots and metadata while building and testing, without weakening production encryption.

### 13.2 Approved approach

Provide **local-only developer preview** behind explicit gates:

- debug build, or
- `DEV_PREVIEW=true`, or
- dedicated developer config profile

### 13.3 What developer preview can do

- open a preview window in the desktop app
- read `manifest.json` from the local working folder
- show screenshot thumbnails and timestamps
- show session timeline and state events
- show whether an upload has been queued, succeeded, or failed

### 13.4 What developer preview must never do

- upload plaintext preview files to Bitbucket
- persist the admin private key locally
- add a backdoor decryption path to the production app
- stay enabled in production builds by default

## 14. UI Design

### 14.1 Main recorder window

Must show:

- large session timer
- current status badge
- `Play` / `Pause` action
- optional `Stop` action
- screenshot interval summary
- upload state for the last completed artifact

### 14.2 Windows bar visibility

Use the native window title to include timer text, for example:

```text
Attendance Recorder - REC 00:18:24
Attendance Recorder - PAUSED 00:18:24
```

This gives visibility in:

- title bar
- taskbar hover/preview title
- task switcher text where supported

If product later requires a richer taskbar indicator, that becomes a platform-specific enhancement.

### 14.3 Developer preview window

Debug-only view with:

- left timeline list
- right screenshot panel
- status event history
- manifest raw JSON tab

## 15. Data Retention

- local working folder may remain until packaging succeeds
- encrypted artifact in `exports/` should remain locally for retry and audit
- plaintext working folder should be removable after successful packaging unless developer preview mode is active
- in dev preview mode, plaintext retention should be time-bounded and clearly labeled

This follows the existing `attendance` philosophy: the encrypted exported report is durable local state, not a temporary upload buffer.

## 16. Error Handling

- screenshot failure: log event, continue session
- zip failure: keep working folder, show recoverable error
- encryption failure: do not upload plaintext
- upload failure: retain encrypted artifact locally and expose retry
- corrupted manifest: block upload and flag developer-visible error
- upload failure must not delete or rewrite the local exported artifact

## 17. Suggested File/Module Changes For The New Implementation Project

These are **analog targets** based on the `attendance` structure, not instructions to edit `attendance` itself.

### Rust / Tauri

- `src-tauri/src/tracking.rs`
  - simplify current tracker into session-oriented play/pause flow while keeping the same local `session/ -> exports/` handoff concept
- `src-tauri/src/capture/screen.rs`
  - keep and adapt periodic screenshot capture
- `src-tauri/src/commands.rs`
  - add session control, preview listing, upload retry commands
  - preserve the `compute once -> write export -> sync existing export` structure used by `sync_report` and `sync_local_report`
- `src-tauri/src/main.rs`
  - register new commands and state
- `crates/tracker-core/src/pack.rs`
  - add manifest-first packaging helpers for session artifacts
- `crates/tracker-core/src/crypto.rs`
  - switch to admin-public-key recipient model
- `src-tauri/src/api.rs`
  - replace `/reports` multipart sync target with Bitbucket upload orchestration, but keep the same “artifact path in, bytes read from disk, sync outcome out” shape

### Frontend

- recorder screen component for visible timer and controls
- developer preview component gated to dev mode
- upload status component

## 18. Testing Strategy

### Unit

- timer accumulation across play/pause cycles
- manifest generation correctness
- zip layout correctness
- encryption succeeds with public key and fails with wrong private key
- upload path generation

### Integration

- record -> pause -> resume -> stop -> package -> encrypt -> write `exports/`
- upload retry after simulated Bitbucket failure
- developer preview visible only in allowed modes

### Manual

- verify screenshots stop during pause
- verify timer text updates in native window title
- verify uploaded file in Bitbucket is `.zip.age` only
- verify artifact can be decrypted only with admin private key in the website workflow

## 19. Open Decisions Deferred

- exact screenshot JPEG quality and resolution
- whether session artifact is finalized per stop action or also auto-sliced by day
- whether Bitbucket upload uses direct file commit API or repository downloads abstraction
- whether employee identity is local-machine based or login-account based

## 20. Recommendation

Implement this as:

- **screen activity only**
- **session-based recorder**
- **admin-public-key encryption**
- **Bitbucket encrypted upload**
- **local developer preview only in debug mode**

This keeps production security aligned with the requirement that only admin can open the zip, while still giving developers a practical way to inspect periodic screenshots and session metadata during development.
