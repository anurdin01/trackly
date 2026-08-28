use crate::crypto;
use crate::types::SessionManifest;
use std::io::{Read, Write};
use std::path::PathBuf;

pub type PackedScreenshot = (PathBuf, Vec<u8>);

pub fn pack_session_artifact(
    manifest: &SessionManifest,
    shots: &[PackedScreenshot],
    public_key: &str,
) -> Result<Vec<u8>, String> {
    let mut zip_buffer = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut zip_buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        zip.start_file("manifest.json", options)
            .map_err(|error| format!("failed to start manifest file: {error}"))?;
        let manifest_json = serde_json::to_vec_pretty(manifest)
            .map_err(|error| format!("manifest json: {error}"))?;
        zip.write_all(&manifest_json)
            .map_err(|error| format!("failed to write manifest: {error}"))?;

        for (path, bytes) in shots {
            let name = path.to_string_lossy().replace('\\', "/");
            zip.start_file(&name, options)
                .map_err(|error| format!("failed to start screenshot file: {error}"))?;
            zip.write_all(bytes)
                .map_err(|error| format!("failed to write screenshot: {error}"))?;
        }

        zip.finish()
            .map_err(|error| format!("failed to finish zip: {error}"))?;
    }

    crypto::encrypt(&zip_buffer.into_inner(), public_key)
}

pub fn unpack_session_artifact(
    encrypted: &[u8],
    private_key: &str,
) -> Result<(SessionManifest, Vec<PackedScreenshot>), String> {
    let zip_bytes = crypto::decrypt(encrypted, private_key)?;
    let cursor = std::io::Cursor::new(zip_bytes);
    let mut archive =
        zip::ZipArchive::new(cursor).map_err(|error| format!("failed to open zip: {error}"))?;
    let mut manifest = None;
    let mut shots = Vec::new();

    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|error| format!("failed to read zip entry: {error}"))?;
        let name = file.name().to_string();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .map_err(|error| format!("failed to read zip entry data: {error}"))?;
        if name == "manifest.json" {
            manifest = Some(
                serde_json::from_slice::<SessionManifest>(&bytes)
                    .map_err(|error| format!("failed to parse manifest: {error}"))?,
            );
        } else {
            shots.push((PathBuf::from(name), bytes));
        }
    }

    let manifest = manifest.ok_or("manifest.json missing from artifact")?;
    Ok((manifest, shots))
}
