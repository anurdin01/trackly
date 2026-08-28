import { useEffect, useState, type MouseEvent } from 'react';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { ReportViewer } from './components/ReportViewer';
import {
  buildWindowTitle,
  formatCurrentDate,
  formatElapsedTime,
  formatWorkdayProgressLabel,
  type RecorderStatus,
  type SessionPreview,
  workdayProgressPercent,
} from './lib/recorder';
import {
  closeReportPanel,
  getRecorderSnapshot,
  getSessionPreviews,
  hideTimerWindow,
  openReportPanel,
  pauseRecorder,
  playRecorder,
  refreshTodayPreview,
  stopRecorder,
  uploadLatestExport,
} from './lib/desktopApi';

type AppProps = {
  mode?: 'main' | 'timer' | 'report';
};

type ViewMode = 'main' | 'timer' | 'report';

const hasTauriBridge = () =>
  typeof window !== 'undefined' &&
  (typeof window.__TAURI_INTERNALS__ !== 'undefined' || typeof window.__TAURI__ !== 'undefined');

function IconPlay() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path d="M8 6.5v11l9-5.5-9-5.5Z" fill="currentColor" />
    </svg>
  );
}

function IconPause() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path d="M7 6h4v12H7zm6 0h4v12h-4z" fill="currentColor" />
    </svg>
  );
}

function IconStop() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <rect x="6" y="6" width="12" height="12" rx="2" fill="currentColor" />
    </svg>
  );
}

function IconReport() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path
        d="M6 4h9l3 3v13H6V4Zm2 2v12h8V8h-3V5.9L8 6Zm2 4h4v2h-4v-2Zm0 4h6v2h-6v-2Z"
        fill="currentColor"
      />
    </svg>
  );
}

function IconUpload() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path
        d="M12 3l4.5 4.5-1.4 1.4-2.1-2.1V15h-2V6.8L8.9 8.9 7.5 7.5 12 3Zm-7 12h2v3h10v-3h2v5H5v-5Z"
        fill="currentColor"
      />
    </svg>
  );
}

function IconCheck() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" aria-hidden="true">
      <path d="m5 12.5 4.5 4.5L19 7" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function IconHide() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path d="M5 11h14v2H5z" fill="currentColor" />
    </svg>
  );
}

function IconGrip() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <circle cx="8" cy="7" r="1.4" fill="currentColor" />
      <circle cx="8" cy="12" r="1.4" fill="currentColor" />
      <circle cx="8" cy="17" r="1.4" fill="currentColor" />
      <circle cx="16" cy="7" r="1.4" fill="currentColor" />
      <circle cx="16" cy="12" r="1.4" fill="currentColor" />
      <circle cx="16" cy="17" r="1.4" fill="currentColor" />
    </svg>
  );
}

export function App({ mode = 'main' }: AppProps) {
  const [viewMode, setViewMode] = useState<ViewMode>(mode);
  const [elapsedSeconds, setElapsedSeconds] = useState(0);
  const [status, setStatus] = useState<RecorderStatus>('Ready');
  const [isPlaying, setIsPlaying] = useState(false);
  const [previews, setPreviews] = useState<SessionPreview[]>([]);
  const [isUploading, setIsUploading] = useState(false);
  const [uploadError, setUploadError] = useState<string | null>(null);
  const [uploadSucceeded, setUploadSucceeded] = useState(false);
  const isTimerMode = viewMode === 'timer';
  const isReportMode = viewMode === 'report';
  const currentDateLabel = formatCurrentDate(new Date());
  // Upload is a manual action the user can trigger anytime, not gated on a
  // package being "ready" - it always packages current data on demand.
  const canUpload = !isUploading;
  const canStop = status === 'Recording' || status === 'Paused';
  const workProgress = workdayProgressPercent(elapsedSeconds);
  const workProgressLabel = formatWorkdayProgressLabel(elapsedSeconds);

  useEffect(() => {
    setViewMode(mode);
  }, [mode]);

  useEffect(() => {
    if (mode === 'timer' || !hasTauriBridge()) {
      return undefined;
    }

    let cancelled = false;
    let cleanup: (() => void) | undefined;

    const attachListener = async () => {
      cleanup = await listen<ViewMode>('trackly:view', (event) => {
        if (cancelled) {
          return;
        }

        if (
          event.payload === 'main' ||
          event.payload === 'report' ||
          event.payload === 'timer'
        ) {
          setViewMode(event.payload);
          // Keep the URL in sync with the current view. This window's view
          // is otherwise only tracked in-memory (via this event), so a dev
          // HMR full-reload (or any other webview reload) would silently
          // fall back to the URL's default view - which was never updated -
          // even though the native window title still says "Report Panel".
          try {
            const url = new URL(window.location.href);
            url.searchParams.set('view', event.payload);
            window.history.replaceState(null, '', url.toString());
          } catch {
            /* best-effort only */
          }
        }
      });
    };

    void attachListener();

    return () => {
      cancelled = true;
      if (cleanup) {
        void cleanup();
      }
    };
  }, [mode]);

  useEffect(() => {
    if (!isReportMode || !hasTauriBridge()) {
      return undefined;
    }

    let cleanup: (() => void) | undefined;

    const attachCloseHandler = async () => {
      cleanup = await getCurrentWindow().onCloseRequested(async (event) => {
        event.preventDefault();
        await closeReportPanel();
      });
    };

    void attachCloseHandler();

    return () => {
      if (cleanup) {
        void cleanup();
      }
    };
  }, [isReportMode]);

  useEffect(() => {
    let cancelled = false;

    const syncSnapshot = async () => {
      try {
        const snapshot = await getRecorderSnapshot();
        if (cancelled) {
          return;
        }
        setElapsedSeconds(snapshot.elapsedSeconds);
        setStatus(snapshot.status);
        setIsPlaying(snapshot.status === 'Recording');
      } catch {
        /* keep last known snapshot */
      }
    };

    void syncSnapshot();

    if (!isTimerMode && !isReportMode) {
      return () => {
        cancelled = true;
      };
    }

    const poller = window.setInterval(() => {
      void syncSnapshot();
    }, 1_000);

    return () => {
      cancelled = true;
      window.clearInterval(poller);
    };
  }, [isReportMode, isTimerMode]);

  useEffect(() => {
    let cancelled = false;

    const loadPreviews = async () => {
      if (isTimerMode) {
        return;
      }

      if (isReportMode) {
        // Best-effort: refresh today's preview so the calendar reflects
        // current progress. A failure here (e.g. right after an app
        // restart, before session state has fully settled) must never wipe
        // out previews that are already safely on disk from before.
        try {
          await refreshTodayPreview();
        } catch {
          /* fall through to reading whatever previews already exist */
        }
      }

      try {
        const sessionPreviews = await getSessionPreviews();
        if (!cancelled) {
          setPreviews(sessionPreviews);
        }
      } catch {
        if (!cancelled) {
          setPreviews([]);
        }
      }
    };

    void loadPreviews();

    return () => {
      cancelled = true;
    };
  }, [isTimerMode, isReportMode]);

  useEffect(() => {
    if (!isPlaying) {
      return undefined;
    }

    const timer = window.setInterval(() => {
      setElapsedSeconds((current) => current + 1);
    }, 1_000);

    return () => {
      window.clearInterval(timer);
    };
  }, [isPlaying]);

  useEffect(() => {
    const title = buildWindowTitle(status, elapsedSeconds);
    document.title = title;
  }, [elapsedSeconds, status]);

  useEffect(() => {
    if (!uploadSucceeded) {
      return undefined;
    }
    const timeout = window.setTimeout(() => setUploadSucceeded(false), 4_000);
    return () => window.clearTimeout(timeout);
  }, [uploadSucceeded]);

  const handlePlay = async () => {
    await playRecorder();
    setIsPlaying(true);
    setStatus('Recording');
  };

  const handlePause = async () => {
    await pauseRecorder();
    setIsPlaying(false);
    setStatus('Paused');
  };

  const handleStop = async () => {
    await stopRecorder(elapsedSeconds);
    setIsPlaying(false);
    setStatus('Ready');
    setElapsedSeconds(0);
    try {
      setPreviews(await getSessionPreviews());
    } catch {
      /* report calendar will pick this up next time it's opened */
    }
  };

  const handleUploadLatest = async () => {
    if (isUploading) {
      return;
    }
    setIsUploading(true);
    setUploadError(null);
    setUploadSucceeded(false);
    try {
      await uploadLatestExport();
      const sessionPreviews = await getSessionPreviews();
      setPreviews(sessionPreviews);
      setUploadSucceeded(true);
    } catch (error) {
      setUploadError(error instanceof Error ? error.message : String(error));
    } finally {
      setIsUploading(false);
    }
  };

  const handleTimerDragStart = async (event: MouseEvent<HTMLDivElement>) => {
    if (event.button !== 0) {
      return;
    }
    try {
      event.preventDefault();
      await getCurrentWindow().startDragging();
    } catch {
      // Ignore when not running inside a Tauri desktop window.
    }
  };

  if (isTimerMode) {
    return (
      <main className="timer-widget-shell">
        <section className="timer-widget panel" aria-label="Floating timer widget">
          <div className="timer-widget-header">
            <div
              className="timer-widget-drag"
              data-tauri-drag-region
              onMouseDown={(event) => void handleTimerDragStart(event)}
            >
              <span className="timer-widget-grip" aria-hidden="true"><IconGrip /></span>
              <p className="timer-widget-label">Trackly Timer</p>
            </div>
            <button type="button" className="timer-widget-hide icon-button" onClick={() => void hideTimerWindow()} aria-label="Hide">
              <IconHide />
            </button>
          </div>
          <div className="timer-widget-timeblock">
            <div className="timer-widget-caption">Active time</div>
            <div className="timer timer-widget-time">{formatElapsedTime(elapsedSeconds)}</div>
          </div>
          <div className="timer-widget-meta">
            <div className="timer-widget-date">{currentDateLabel}</div>
            <div className={`status-pill status-pill-${status.toLowerCase()}`}>{status}</div>
          </div>
          <div className="timer-widget-progress" aria-label="Daily progress summary">
            <div className="timer-widget-progress-head">
              <span className="timer-widget-progress-label">Daily progress</span>
              <strong>{workProgress}%</strong>
            </div>
            <div className="timer-widget-progress-track" aria-label="8 hour workday progress">
              <div className="timer-widget-progress-fill" style={{ width: `${workProgress}%` }} />
            </div>
            <div className="timer-widget-progress-meta">
              <span>{workProgressLabel}</span>
              <span>{isUploading ? 'Uploading...' : 'Upload anytime'}</span>
            </div>
          </div>
          <div className="controls timer-widget-controls">
            {isPlaying ? (
              <button type="button" className="timer-action timer-action-primary" onClick={handlePause}>
                <span className="button-icon" aria-hidden="true"><IconPause /></span>
                <span>Pause</span>
              </button>
            ) : (
              <button type="button" className="timer-action timer-action-primary" onClick={handlePlay}>
                <span className="button-icon" aria-hidden="true"><IconPlay /></span>
                <span>Play</span>
              </button>
            )}
            {canStop ? (
              <button
                type="button"
                className="timer-action timer-action-stop"
                onClick={() => void handleStop()}
                title="Stop tracking and finalize today's package"
              >
                <span className="button-icon" aria-hidden="true"><IconStop /></span>
                <span>Stop</span>
              </button>
            ) : null}
            <button type="button" className="timer-action timer-action-secondary" onClick={() => void openReportPanel()}>
              <span className="button-icon" aria-hidden="true"><IconReport /></span>
              <span>Report</span>
            </button>
          </div>
          <button
            type="button"
            className={`timer-upload-action${uploadSucceeded ? ' timer-upload-action-success' : ''}`}
            onClick={() => void handleUploadLatest()}
            disabled={!canUpload}
            title="Upload the current package to S3"
          >
            <span className="button-icon" aria-hidden="true">
              {uploadSucceeded ? <IconCheck /> : <IconUpload />}
            </span>
            <span>{isUploading ? 'Uploading...' : uploadSucceeded ? 'Uploaded' : 'Upload Report'}</span>
          </button>
          {uploadError ? (
            <p className="timer-upload-error" role="alert">
              {uploadError}
            </p>
          ) : null}
          {uploadSucceeded ? (
            <p className="timer-upload-success" role="status">
              Uploaded successfully.
            </p>
          ) : null}
        </section>
      </main>
    );
  }

  if (isReportMode) {
    return (
      <main className="report-panel-shell">
        <ReportViewer previews={previews} />
      </main>
    );
  }

  return (
    <main>
      <h1>Trackly</h1>
      <p className="muted">
        Screen-activity recorder prototype with local export preview and S3 upload flow.
      </p>
      <ReportViewer previews={previews} />
    </main>
  );
}
