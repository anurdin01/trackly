use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionStatusEvent {
    #[serde(rename = "type")]
    pub event_type: String,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestScreenshot {
    pub file: String,
    pub captured_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionManifest {
    pub schema_version: i32,
    pub session_id: String,
    pub employee_id: String,
    pub employee_label: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub recording_seconds: i64,
    pub paused_seconds: i64,
    pub status: String,
    pub status_events: Vec<SessionStatusEvent>,
    pub screenshots: Vec<ManifestScreenshot>,
}
