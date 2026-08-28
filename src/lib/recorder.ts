export type RecorderStatus = 'Ready' | 'Recording' | 'Paused' | 'Stopped';

export type ExportPreview = {
  sessionId: string;
  status: 'local' | 'uploaded';
  manifestJson: string;
  remotePath?: string;
};

export type ScreenshotPreview = {
  file: string;
  capturedAt: string;
  dataUrl: string;
};

export type SessionPreview = {
  sessionId: string;
  status: string;
  manifestJson: string;
  screenshots: ScreenshotPreview[];
  uploaded: boolean;
  remotePath?: string;
};

export type ExportManifestSummary = {
  startedAt?: string;
  endedAt?: string;
  recordingSeconds: number;
  pausedSeconds: number;
  status?: string;
};

export const formatElapsedTime = (seconds: number) => {
  const hours = Math.floor(seconds / 3600)
    .toString()
    .padStart(2, '0');
  const minutes = Math.floor((seconds % 3600) / 60)
    .toString()
    .padStart(2, '0');
  const remainingSeconds = Math.floor(seconds % 60)
    .toString()
    .padStart(2, '0');
  return `${hours}:${minutes}:${remainingSeconds}`;
};

export const buildWindowTitle = (status: RecorderStatus, elapsedSeconds: number) => {
  const time = formatElapsedTime(elapsedSeconds);
  if (status === 'Recording') {
    return `Trackly - REC ${time}`;
  }
  if (status === 'Paused') {
    return `Trackly - PAUSED ${time}`;
  }
  return `Trackly - ${status.toUpperCase()} ${time}`;
};

export const formatCurrentDate = (date: Date) =>
  new Intl.DateTimeFormat('en-GB', {
    weekday: 'short',
    day: '2-digit',
    month: 'short',
    year: 'numeric',
  }).format(date);

export const formatClockTime = (iso?: string) => {
  if (!iso) {
    return '--:--:--';
  }

  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return '--:--:--';
  }

  return new Intl.DateTimeFormat('en-GB', {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hour12: false,
  }).format(date);
};

export const parseExportManifestSummary = (manifestJson: string): ExportManifestSummary => {
  try {
    const manifest = JSON.parse(manifestJson) as Partial<{
      started_at: string;
      ended_at: string;
      recording_seconds: number;
      paused_seconds: number;
      status: string;
    }>;

    return {
      startedAt: manifest.started_at,
      endedAt: manifest.ended_at,
      recordingSeconds:
        typeof manifest.recording_seconds === 'number'
          ? Math.min(Math.max(manifest.recording_seconds, 0), 8 * 60 * 60)
          : 0,
      pausedSeconds: typeof manifest.paused_seconds === 'number' ? manifest.paused_seconds : 0,
      status: manifest.status,
    };
  } catch {
    return {
      recordingSeconds: 0,
      pausedSeconds: 0,
    };
  }
};

export const buildWorkWindowLabel = (startedAt?: string, endedAt?: string) =>
  `${formatClockTime(startedAt)} - ${formatClockTime(endedAt)}`;

export const workdayProgressPercent = (recordingSeconds: number, targetSeconds = 8 * 60 * 60) =>
  Math.min(100, Math.round((Math.max(recordingSeconds, 0) / targetSeconds) * 100));

export const formatWorkdayProgressLabel = (recordingSeconds: number, targetSeconds = 8 * 60 * 60) =>
  `${formatElapsedTime(recordingSeconds)} / ${formatElapsedTime(targetSeconds)}`;

export const formatDurationOnly = (seconds: number) => formatElapsedTime(Math.max(seconds, 0));

export const createExportPreview = (elapsedSeconds: number): ExportPreview => {
  const sessionId = `session-${Date.now()}`;
  const manifestJson = JSON.stringify(
    {
      schema_version: 1,
      session_id: sessionId,
      started_at: new Date().toISOString(),
      ended_at: new Date().toISOString(),
      recording_seconds: elapsedSeconds,
      paused_seconds: 0,
      status: 'stopped',
    },
    null,
    2,
  );

  return {
    sessionId,
    status: 'local',
    manifestJson,
  };
};

export const createSessionPreview = (elapsedSeconds: number): SessionPreview => {
  const sessionId = `session-${Date.now()}`;
  const capturedAt = new Date().toISOString();

  return {
    sessionId,
    status: 'stopped',
    manifestJson: JSON.stringify(
      {
        schema_version: 1,
        session_id: sessionId,
        started_at: capturedAt,
        ended_at: capturedAt,
        recording_seconds: elapsedSeconds,
        paused_seconds: 0,
        status: 'stopped',
        screenshots: [
          {
            file: 'screenshots/capture-0001.svg',
            captured_at: capturedAt,
          },
        ],
      },
      null,
      2,
    ),
    screenshots: [
      {
        file: 'screenshots/capture-0001.svg',
        capturedAt,
        dataUrl:
          'data:image/svg+xml;utf8,<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180"><rect width="320" height="180" fill="%230f172a"/><text x="20" y="80" fill="%23f8fafc" font-size="20">Preview</text><text x="20" y="112" fill="%2394a3b8" font-size="14">Developer-only session capture</text></svg>',
      },
    ],
    uploaded: false,
  };
};
