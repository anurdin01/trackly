use crate::types::SessionStatusEvent;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum RecordingState {
    Recording,
    Paused,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecorderSnapshot {
    pub session_id: String,
    pub recording_seconds: i64,
    pub paused_seconds: i64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecorderSession {
    session_id: String,
    started_at_ts: i64,
    state: RecordingState,
    last_transition_ts: i64,
    recording_seconds: i64,
    paused_seconds: i64,
    events: Vec<SessionStatusEvent>,
}

impl RecorderSession {
    pub fn new(session_id: &str, started_at_ts: i64) -> Self {
        Self {
            session_id: session_id.to_string(),
            started_at_ts,
            state: RecordingState::Recording,
            last_transition_ts: started_at_ts,
            recording_seconds: 0,
            paused_seconds: 0,
            events: vec![SessionStatusEvent {
                event_type: "recording_started".into(),
                at: started_at_ts.to_string(),
            }],
        }
    }

    pub fn pause(&mut self, now_ts: i64) {
        if self.state != RecordingState::Recording {
            return;
        }
        self.recording_seconds += now_ts - self.last_transition_ts;
        self.last_transition_ts = now_ts;
        self.state = RecordingState::Paused;
        self.events.push(SessionStatusEvent {
            event_type: "paused".into(),
            at: now_ts.to_string(),
        });
    }

    pub fn resume(&mut self, now_ts: i64) {
        if self.state != RecordingState::Paused {
            return;
        }
        self.paused_seconds += now_ts - self.last_transition_ts;
        self.last_transition_ts = now_ts;
        self.state = RecordingState::Recording;
        self.events.push(SessionStatusEvent {
            event_type: "resumed".into(),
            at: now_ts.to_string(),
        });
    }

    pub fn stop(&mut self, now_ts: i64) {
        match self.state {
            RecordingState::Recording => {
                self.recording_seconds += now_ts - self.last_transition_ts;
            }
            RecordingState::Paused => {
                self.paused_seconds += now_ts - self.last_transition_ts;
            }
            RecordingState::Stopped => return,
        }
        self.last_transition_ts = now_ts;
        self.state = RecordingState::Stopped;
        self.events.push(SessionStatusEvent {
            event_type: "stopped".into(),
            at: now_ts.to_string(),
        });
    }

    pub fn pause_for_daily_limit(&mut self, now_ts: i64, max_recording_seconds: i64) {
        if self.state != RecordingState::Recording {
            return;
        }
        let elapsed_since_transition = now_ts.saturating_sub(self.last_transition_ts);
        self.recording_seconds =
            (self.recording_seconds + elapsed_since_transition).min(max_recording_seconds);
        self.last_transition_ts = now_ts;
        self.state = RecordingState::Paused;
        self.events.push(SessionStatusEvent {
            event_type: "paused".into(),
            at: now_ts.to_string(),
        });
    }

    pub fn snapshot(&self, now_ts: i64) -> RecorderSnapshot {
        let mut recording_seconds = self.recording_seconds;
        let mut paused_seconds = self.paused_seconds;
        match self.state {
            RecordingState::Recording => recording_seconds += now_ts - self.last_transition_ts,
            RecordingState::Paused => paused_seconds += now_ts - self.last_transition_ts,
            RecordingState::Stopped => {}
        }
        RecorderSnapshot {
            session_id: self.session_id.clone(),
            recording_seconds,
            paused_seconds,
            status: match self.state {
                RecordingState::Recording => "recording",
                RecordingState::Paused => "paused",
                RecordingState::Stopped => "stopped",
            }
            .into(),
        }
    }

    pub fn started_at_ts(&self) -> i64 {
        self.started_at_ts
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn is_recording(&self) -> bool {
        self.state == RecordingState::Recording
    }

    pub fn is_paused(&self) -> bool {
        self.state == RecordingState::Paused
    }

    pub fn is_stopped(&self) -> bool {
        self.state == RecordingState::Stopped
    }

    pub fn clamp_recording_seconds(&mut self, max_recording_seconds: i64) -> bool {
        if self.recording_seconds <= max_recording_seconds {
            return false;
        }
        self.recording_seconds = max_recording_seconds;
        true
    }

    pub fn status_events(&self) -> &[SessionStatusEvent] {
        &self.events
    }
}
