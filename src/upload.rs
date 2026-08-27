use crate::api::object_path;
use crate::types::SessionManifest;
use reqwest::blocking::{multipart, Client};
use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct BitbucketAppPasswordAuth {
    pub username: String,
    pub app_password: String,
}

#[derive(Debug, Clone)]
pub struct BitbucketUploadConfig {
    pub base_url: String,
    pub workspace: String,
    pub repo_slug: String,
    pub branch: String,
    pub auth: BitbucketAppPasswordAuth,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadOutcome {
    pub remote_path: String,
    pub commit_hash: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BitbucketCommitResponse {
    hash: Option<String>,
}

pub fn upload_export(
    config: &BitbucketUploadConfig,
    export_path: &Path,
    manifest: &SessionManifest,
) -> Result<UploadOutcome, String> {
    let filename = export_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("export filename missing")?;
    let remote_path = object_path(&manifest.employee_id, &manifest.started_at[..10], filename);
    let bytes = std::fs::read(export_path).map_err(|error| format!("read export: {error}"))?;

    let file_part = multipart::Part::bytes(bytes)
        .file_name(filename.to_string())
        .mime_str("application/octet-stream")
        .map_err(|error| format!("multipart content-type: {error}"))?;

    let form = multipart::Form::new()
        .text(
            "message",
            format!("Upload tracking artifact for {}", manifest.session_id),
        )
        .text("branch", config.branch.clone())
        .part(remote_path.clone(), file_part);

    let url = format!(
        "{}/repositories/{}/{}/src",
        config.base_url.trim_end_matches('/'),
        config.workspace,
        config.repo_slug
    );

    let response = Client::new()
        .post(url)
        .basic_auth(&config.auth.username, Some(&config.auth.app_password))
        .multipart(form)
        .send()
        .map_err(|error| format!("upload request failed: {error}"))?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().unwrap_or_default();
        return Err(format!("bitbucket upload failed with {status}: {body}"));
    }

    let body: BitbucketCommitResponse = response
        .json()
        .map_err(|error| format!("failed to parse upload response: {error}"))?;

    Ok(UploadOutcome {
        remote_path,
        commit_hash: body.hash,
    })
}
