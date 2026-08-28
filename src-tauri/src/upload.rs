use crate::api::object_path;
use crate::types::SessionManifest;
use hmac::{Hmac, Mac};
use reqwest::blocking::Client;
use sha2::{Digest, Sha256};
use std::path::Path;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone)]
pub struct S3UploadConfig {
    /// Path-style endpoint, e.g. "https://sin1.contabostorage.com".
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key: String,
    pub secret_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadOutcome {
    pub remote_path: String,
}

/// AWS SigV4 percent-encoding: unreserved chars pass through, everything else
/// (including '/' unless explicitly kept) is escaped as uppercase %XX.
fn uri_encode(input: &str, keep_slash: bool) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        let is_unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if is_unreserved || (keep_slash && byte == b'/') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn hmac_sha256(key: &[u8], data: &str) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts key of any length");
    mac.update(data.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Sign and PUT `bytes` to `{endpoint}/{bucket}/{key}` using AWS SigV4,
/// the auth scheme Contabo's S3-compatible object storage expects.
fn put_object(config: &S3UploadConfig, key: &str, bytes: &[u8]) -> Result<(), String> {
    let endpoint_url =
        reqwest::Url::parse(&config.endpoint).map_err(|error| format!("bad S3 endpoint: {error}"))?;
    let host = endpoint_url
        .host_str()
        .ok_or("S3 endpoint has no host")?
        .to_string();

    let now = chrono::Utc::now();
    let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date_stamp = now.format("%Y%m%d").to_string();

    let payload_hash = sha256_hex(bytes);
    let canonical_uri = format!(
        "/{}/{}",
        uri_encode(&config.bucket, false),
        uri_encode(key, true)
    );
    let canonical_headers = format!(
        "host:{host}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n"
    );
    let signed_headers = "host;x-amz-content-sha256;x-amz-date";
    let canonical_request = format!(
        "PUT\n{canonical_uri}\n\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );

    let credential_scope = format!("{date_stamp}/{}/s3/aws4_request", config.region);
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );

    let k_date = hmac_sha256(format!("AWS4{}", config.secret_key).as_bytes(), &date_stamp);
    let k_region = hmac_sha256(&k_date, &config.region);
    let k_service = hmac_sha256(&k_region, "s3");
    let k_signing = hmac_sha256(&k_service, "aws4_request");
    let signature = hex::encode(hmac_sha256(&k_signing, &string_to_sign));

    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={}/{credential_scope}, SignedHeaders={signed_headers}, Signature={signature}",
        config.access_key
    );

    let url = format!(
        "{}/{}/{}",
        config.endpoint.trim_end_matches('/'),
        uri_encode(&config.bucket, false),
        uri_encode(key, true)
    );

    let response = Client::new()
        .put(url)
        .header("host", host)
        .header("x-amz-date", amz_date)
        .header("x-amz-content-sha256", payload_hash)
        .header("authorization", authorization)
        .header("content-type", "application/octet-stream")
        .body(bytes.to_vec())
        .send()
        .map_err(|error| format!("S3 upload request failed: {error}"))?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().unwrap_or_default();
        return Err(format!("S3 upload failed with {status}: {body}"));
    }
    Ok(())
}

pub fn upload_export(
    config: &S3UploadConfig,
    export_path: &Path,
    manifest: &SessionManifest,
) -> Result<UploadOutcome, String> {
    let filename = export_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("export filename missing")?;
    let remote_path = object_path(&manifest.employee_id, &manifest.started_at[..10], filename);
    let bytes = std::fs::read(export_path).map_err(|error| format!("read export: {error}"))?;

    put_object(config, &remote_path, &bytes)?;

    Ok(UploadOutcome { remote_path })
}
