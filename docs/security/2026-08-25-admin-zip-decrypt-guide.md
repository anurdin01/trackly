# Admin Zip Decrypt Guide For Website Dashboard

**Date:** 2026-08-25  
**Status:** Draft for review

## Purpose

This document defines how the future admin website should decrypt uploaded tracking artifacts produced by the Tauri desktop app.

The desktop app uploads files in this format:

```text
tracking-<employee>-<date>-<session_id>.zip.age
```

The payload inside the encrypted file is:

```text
tracking-<employee>-<date>-<session_id>.zip
  manifest.json
  screenshots/
```

## Security Model

- desktop app holds only the **admin public key**
- website dashboard uses the **admin private key** to decrypt
- Bitbucket stores only encrypted `.zip.age` artifacts
- no plaintext report must be stored in Bitbucket

## Recommended Crypto

Use **age** with an X25519 key pair.

Example:

```text
Public key: age1...
Private key: AGE-SECRET-KEY-1...
```

## Dashboard Decrypt Flow

1. Admin selects or opens a report record in the dashboard
2. Backend fetches the `.zip.age` file from Bitbucket
3. Backend loads the admin private key from a secure source
4. Backend decrypts the `.zip.age` bytes into a zip buffer
5. Backend opens the zip in memory
6. Backend reads `manifest.json`
7. Backend exposes manifest fields and screenshot files to the dashboard UI
8. Backend avoids persisting plaintext unless explicitly needed for temporary processing

## Required Backend Inputs

- Bitbucket repository identifier
- stored file path
- admin private key
- optional key id or key version metadata

## Pseudocode

```text
encrypted = bitbucket.download(path)
zip_bytes = age.decrypt(encrypted, ADMIN_PRIVATE_KEY)
archive = unzip(zip_bytes)
manifest = parse_json(archive["manifest.json"])
screenshots = archive["screenshots/*"]
return { manifest, screenshots }
```

## Node.js Example Shape

```ts
type DecryptedTrackingReport = {
  manifest: {
    schema_version: number;
    session_id: string;
    employee_id: string;
    started_at: string;
    ended_at: string;
    recording_seconds: number;
    paused_seconds: number;
    status: string;
    status_events: Array<{ type: string; at: string }>;
    screenshots: Array<{ file: string; captured_at: string }>;
  };
  screenshots: Array<{
    path: string;
    bytes: Buffer;
    mimeType: "image/jpeg";
  }>;
};
```

## Backend Handling Rules

- fail closed if decryption fails
- fail closed if `manifest.json` is missing
- reject artifacts with unsupported `schema_version`
- do not trust filename alone; inspect zip contents
- log key version used for decryption, but never log the private key

## Private Key Storage Options

Preferred options:

1. secret manager
2. encrypted environment variable injected at runtime
3. HSM/KMS-backed secret retrieval

Avoid:

- committing the private key to the repo
- embedding it in frontend code
- storing it in browser local storage

## Temporary File Rules

If the dashboard backend must write temporary files:

- use OS temp storage
- delete temp plaintext zip immediately after extraction
- do not keep extracted screenshots longer than necessary
- never copy plaintext artifacts back to Bitbucket

## Suggested API Contract For The Future Dashboard

### `GET /admin/tracking-reports/:id`

Returns summary metadata only:

- employee
- date
- duration
- screenshot count
- upload source path

### `POST /admin/tracking-reports/:id/decrypt`

Performs decryption and returns:

- manifest payload
- screenshot URLs or streamed image responses

### `GET /admin/tracking-reports/:id/screenshots/:index`

Streams a specific screenshot after authorization.

## Authorization Requirements

- only admin-role users may call decrypt endpoints
- every decrypt action should be audit-logged
- the decrypted result should be scoped to the requesting admin session

## Key Rotation Guidance

- add `key_version` to report metadata or manifest
- keep old private keys available until historical artifacts are migrated or expired
- decrypt flow should select the right private key by version

## Developer Note

Developer preview in the desktop app must inspect the **local pre-encryption working folder**, not the final `.zip.age` artifact. That preserves the rule that only admin can decrypt the uploaded artifact.

## Acceptance Criteria

- dashboard can decrypt a valid `.zip.age` artifact using only the admin private key
- dashboard cannot decrypt with a wrong key
- dashboard reads `manifest.json` and screenshot files successfully
- no plaintext tracking file is stored in Bitbucket
