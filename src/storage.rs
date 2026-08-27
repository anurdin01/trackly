use crate::pack::unpack_session_artifact;
use crate::pack::{pack_session_artifact, PackedScreenshot};
use crate::types::SessionManifest;
use std::path::{Path, PathBuf};

fn session_root(workspace_root: &Path) -> PathBuf {
    workspace_root.join("session")
}

pub fn write_encrypted_export(
    workspace_root: &Path,
    manifest: &SessionManifest,
    shots: &[PackedScreenshot],
    public_key: &str,
) -> Result<PathBuf, String> {
    let exports_dir = workspace_root.join("exports");
    std::fs::create_dir_all(&exports_dir)
        .map_err(|error| format!("failed to create exports dir: {error}"))?;

    let date = &manifest.started_at[..10];
    let filename = format!(
        "tracking-{}-{}-{}.zip.age",
        manifest.employee_id, date, manifest.session_id
    );
    let export_path = exports_dir.join(filename);
    let encrypted = pack_session_artifact(manifest, shots, public_key)?;
    std::fs::write(&export_path, encrypted)
        .map_err(|error| format!("failed to write export: {error}"))?;
    Ok(export_path)
}

pub fn list_exports(workspace_root: &Path) -> Result<Vec<PathBuf>, String> {
    let exports_dir = workspace_root.join("exports");
    if !exports_dir.exists() {
        return Ok(Vec::new());
    }

    let mut entries = Vec::new();
    for entry in std::fs::read_dir(&exports_dir)
        .map_err(|error| format!("failed to read exports dir: {error}"))?
    {
        let path = entry
            .map_err(|error| format!("failed to read exports entry: {error}"))?
            .path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("age") {
            entries.push(path);
        }
    }
    entries.sort();
    Ok(entries)
}

pub fn write_session_preview(
    workspace_root: &Path,
    manifest: &SessionManifest,
    shots: &[PackedScreenshot],
) -> Result<PathBuf, String> {
    let preview_dir = session_root(workspace_root).join(&manifest.session_id);
    let screenshots_dir = preview_dir.join("screenshots");
    std::fs::create_dir_all(&screenshots_dir)
        .map_err(|error| format!("failed to create session screenshots dir: {error}"))?;

    let manifest_path = preview_dir.join("manifest.json");
    let manifest_json = serde_json::to_vec_pretty(manifest)
        .map_err(|error| format!("failed to serialize session manifest: {error}"))?;
    std::fs::write(&manifest_path, manifest_json)
        .map_err(|error| format!("failed to write session manifest: {error}"))?;

    for (relative_path, bytes) in shots {
        let screenshot_path = preview_dir.join(relative_path);
        if let Some(parent) = screenshot_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("failed to create screenshot parent: {error}"))?;
        }
        std::fs::write(&screenshot_path, bytes)
            .map_err(|error| format!("failed to write screenshot preview: {error}"))?;
    }

    Ok(preview_dir)
}

pub fn list_session_previews(workspace_root: &Path) -> Result<Vec<PathBuf>, String> {
    let session_dir = session_root(workspace_root);
    if !session_dir.exists() {
        return Ok(Vec::new());
    }

    let mut entries = Vec::new();
    for entry in std::fs::read_dir(&session_dir)
        .map_err(|error| format!("failed to read session dir: {error}"))?
    {
        let path = entry
            .map_err(|error| format!("failed to read session entry: {error}"))?
            .path();
        if path.is_dir() && path.join("manifest.json").exists() {
            entries.push(path);
        }
    }
    entries.sort();
    entries.reverse();
    Ok(entries)
}

pub fn read_session_preview(
    preview_dir: &Path,
) -> Result<(SessionManifest, Vec<PackedScreenshot>), String> {
    let manifest_bytes = std::fs::read(preview_dir.join("manifest.json"))
        .map_err(|error| format!("failed to read session manifest: {error}"))?;
    let manifest: SessionManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|error| format!("failed to decode session manifest: {error}"))?;

    let mut shots = Vec::new();
    for screenshot in &manifest.screenshots {
        let relative_path = PathBuf::from(&screenshot.file);
        let bytes = std::fs::read(preview_dir.join(&relative_path))
            .map_err(|error| format!("failed to read session screenshot: {error}"))?;
        shots.push((relative_path, bytes));
    }

    Ok((manifest, shots))
}

pub fn read_export_manifest(
    export_path: &Path,
    private_key: &str,
) -> Result<SessionManifest, String> {
    let bytes =
        std::fs::read(export_path).map_err(|error| format!("failed to read export: {error}"))?;
    let (manifest, _) = unpack_session_artifact(&bytes, private_key)?;
    Ok(manifest)
}
