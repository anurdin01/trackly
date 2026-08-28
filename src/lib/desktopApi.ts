import { invoke } from '@tauri-apps/api/core';
import { emitTo } from '@tauri-apps/api/event';
import {
  createExportPreview,
  createSessionPreview,
  type ExportPreview,
  type RecorderStatus,
  type SessionPreview,
} from './recorder';

type DesktopSnapshot = {
  session_id: string | null;
  recording_seconds: number;
  paused_seconds: number;
  status: string;
};

type DesktopExportRecord = {
  session_id: string;
  status: string;
  remote_path: string | null;
  export_path: string;
  manifest_json: string;
};

type DesktopSessionPreviewRecord = {
  session_id: string;
  status: string;
  manifest_json: string;
  screenshots: Array<{
    file: string;
    captured_at: string;
    data_url: string;
  }>;
  uploaded: boolean;
  remote_path: string | null;
};

declare global {
  interface Window {
    __TAURI__?: {
      core?: unknown;
    };
    __TAURI_INTERNALS__?: unknown;
  }
}

const localState = {
  status: 'Ready' as RecorderStatus,
  elapsedSeconds: 0,
  sessionId: null as string | null,
  exports: [] as ExportPreview[],
  previews: [] as SessionPreview[],
  startedAtMs: null as number | null,
};

export function resetDesktopApiForTests() {
  localState.status = 'Ready';
  localState.elapsedSeconds = 0;
  localState.sessionId = null;
  localState.exports = [];
  localState.previews = [];
  localState.startedAtMs = null;
}

const hasTauriBridge = () =>
  typeof window !== 'undefined' &&
  (typeof window.__TAURI_INTERNALS__ !== 'undefined' || typeof window.__TAURI__ !== 'undefined');

const localElapsedSeconds = () => {
  if (localState.status !== 'Recording' || localState.startedAtMs === null) {
    return localState.elapsedSeconds;
  }
  return localState.elapsedSeconds + Math.floor((Date.now() - localState.startedAtMs) / 1_000);
};

const toUiStatus = (status: string): RecorderStatus => {
  switch (status.toLowerCase()) {
    case 'recording':
      return 'Recording';
    case 'paused':
      return 'Paused';
    case 'stopped':
      return 'Stopped';
    default:
      return 'Ready';
  }
};

const toUiExport = (record: DesktopExportRecord): ExportPreview => ({
  sessionId: record.session_id,
  status: record.remote_path ? 'uploaded' : 'local',
  manifestJson: record.manifest_json,
  remotePath: record.remote_path ?? undefined,
});

const toUiPreview = (record: DesktopSessionPreviewRecord): SessionPreview => ({
  sessionId: record.session_id,
  status: record.status,
  manifestJson: record.manifest_json,
  screenshots: record.screenshots.map((screenshot) => ({
    file: screenshot.file,
    capturedAt: screenshot.captured_at,
    dataUrl: screenshot.data_url,
  })),
  uploaded: record.uploaded,
  remotePath: record.remote_path ?? undefined,
});

export async function getRecorderSnapshot() {
  if (!hasTauriBridge()) {
    return {
      sessionId: localState.sessionId,
      elapsedSeconds: localElapsedSeconds(),
      status: localState.status,
      exports: [...localState.exports],
      previews: [...localState.previews],
    };
  }

  const snapshot = await invoke<DesktopSnapshot>('current_snapshot');
  const records = await invoke<DesktopExportRecord[]>('list_exports');
  return {
    sessionId: snapshot.session_id,
    elapsedSeconds: snapshot.recording_seconds,
    status: toUiStatus(snapshot.status),
    exports: records.map(toUiExport),
    previews: [] as SessionPreview[],
  };
}

export async function getSessionPreviews() {
  if (!hasTauriBridge()) {
    return [...localState.previews];
  }

  const previews = await invoke<DesktopSessionPreviewRecord[]>('list_session_previews');
  return previews.map(toUiPreview);
}

/**
 * Refresh today's preview from current progress, regardless of Play/Pause
 * state, so the Report Calendar doesn't need a Stop, Upload, or the
 * midnight rollover to show what's already been captured today.
 */
export async function refreshTodayPreview() {
  if (!hasTauriBridge()) {
    // Fallback mode has no real capture pipeline to snapshot from.
    return;
  }
  await invoke('refresh_today_preview');
}

export async function playRecorder() {
  if (!hasTauriBridge()) {
    if (localState.status !== 'Recording') {
      localState.startedAtMs = Date.now();
    }
    localState.status = 'Recording';
    localState.sessionId ??= `session-${Date.now()}`;
    return;
  }
  await invoke('start_or_resume');
}

export async function pauseRecorder() {
  if (!hasTauriBridge()) {
    localState.elapsedSeconds = localElapsedSeconds();
    localState.startedAtMs = null;
    localState.status = 'Paused';
    return;
  }
  await invoke('pause_recording');
}

export async function stopRecorder(elapsedSeconds: number) {
  if (!hasTauriBridge()) {
    localState.status = 'Stopped';
    if (elapsedSeconds > 0) {
      localState.exports = [createExportPreview(elapsedSeconds), ...localState.exports];
      localState.previews = [createSessionPreview(elapsedSeconds), ...localState.previews];
    }
    localState.sessionId = null;
    localState.elapsedSeconds = 0;
    localState.startedAtMs = null;
    return;
  }
  await invoke('stop_recording');
}

export async function setWindowTimerLabel(label: string) {
  if (!hasTauriBridge()) {
    return;
  }
  await invoke('set_window_timer_label', { label });
}

export async function uploadLatestExport() {
  if (!hasTauriBridge()) {
    // Manual upload is always available: package current progress on demand
    // when nothing has been finalized yet, so the upload reflects live data.
    let latestExport = localState.exports[0];
    if (!latestExport) {
      if (!localState.sessionId) {
        throw new Error('Nothing to upload yet - start tracking first.');
      }
      latestExport = createExportPreview(localElapsedSeconds());
      localState.exports = [latestExport, ...localState.exports];
    }
    latestExport.status = 'uploaded';
    latestExport.remotePath = `reports/emp-local/${new Date().toISOString().slice(0, 10)}/${latestExport.sessionId}.zip.age`;
    return;
  }
  await invoke('upload_latest_export');
}

export async function openReportPanel() {
  if (!hasTauriBridge()) {
    return;
  }
  await emitTo('main', 'trackly:view', 'report');
  await invoke('open_report_panel');
}

export async function closeReportPanel() {
  if (!hasTauriBridge()) {
    return;
  }
  await emitTo('main', 'trackly:view', 'main');
  await invoke('close_report_panel');
}

export async function hideTimerWindow() {
  if (!hasTauriBridge()) {
    return;
  }
  await invoke('hide_timer_window');
}
