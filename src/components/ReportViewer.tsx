import { useEffect, useMemo, useState } from 'react';
import { parseExportManifestSummary, type ScreenshotPreview, type SessionPreview } from '../lib/recorder';

type ReportViewerProps = {
  previews: SessionPreview[];
};

const WEEKDAY_LABELS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const MONTH_LABEL_FORMAT = new Intl.DateTimeFormat('en-GB', { month: 'long', year: 'numeric' });
const SELECTED_DATE_FORMAT = new Intl.DateTimeFormat('en-GB', {
  weekday: 'long',
  day: 'numeric',
  month: 'long',
  year: 'numeric',
});

function IconImageStack() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" aria-hidden="true">
      <rect x="3.5" y="6.5" width="14" height="11" rx="2" />
      <path d="m3.5 14.5 3.6-3.6a1.5 1.5 0 0 1 2.12 0l3.28 3.28" />
      <circle cx="8" cy="10" r="1.25" />
      <path d="M7.5 4.5h11a2 2 0 0 1 2 2v9" />
    </svg>
  );
}

function IconClose() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true">
      <path d="M6 6l12 12M18 6 6 18" strokeLinecap="round" />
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

const dateKey = (year: number, month: number, day: number) =>
  `${year}-${String(month + 1).padStart(2, '0')}-${String(day).padStart(2, '0')}`;

const formatSelectedDateLabel = (key: string): string => {
  const [year, month, day] = key.split('-').map(Number);
  if (!year || !month || !day) {
    return key;
  }
  return SELECTED_DATE_FORMAT.format(new Date(year, month - 1, day));
};

const localDateKeyFromIso = (iso?: string): string | null => {
  if (!iso) {
    return null;
  }
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return null;
  }
  return dateKey(date.getFullYear(), date.getMonth(), date.getDate());
};

type CalendarCell = {
  key: string;
  day: number;
  hasData: boolean;
  uploaded: boolean;
};

type DayEntry = {
  shots: ScreenshotPreview[];
  uploaded: boolean;
};

export function ReportViewer({ previews }: ReportViewerProps) {
  const today = new Date();
  const todayKey = dateKey(today.getFullYear(), today.getMonth(), today.getDate());
  const [viewYear, setViewYear] = useState(today.getFullYear());
  const [viewMonth, setViewMonth] = useState(today.getMonth());
  const [viewingDate, setViewingDate] = useState<string | null>(null);
  const [lightboxShot, setLightboxShot] = useState<ScreenshotPreview | null>(null);

  const dayMap = useMemo(() => {
    const map = new Map<string, DayEntry>();
    for (const preview of previews) {
      const summary = parseExportManifestSummary(preview.manifestJson);
      const key = localDateKeyFromIso(summary.startedAt);
      if (!key) {
        continue;
      }
      const entry = map.get(key) ?? { shots: [], uploaded: false };
      entry.shots.push(...preview.screenshots);
      // A day can have more than one session (multiple Stop/Start cycles);
      // treat it as "uploaded" once any of them has reached S3.
      entry.uploaded = entry.uploaded || preview.uploaded;
      map.set(key, entry);
    }
    for (const entry of map.values()) {
      entry.shots.sort((a, b) => a.capturedAt.localeCompare(b.capturedAt));
    }
    return map;
  }, [previews]);

  const monthLabel = MONTH_LABEL_FORMAT.format(new Date(viewYear, viewMonth, 1));
  const startWeekday = new Date(viewYear, viewMonth, 1).getDay();
  const daysInMonth = new Date(viewYear, viewMonth + 1, 0).getDate();

  const cells: Array<CalendarCell | null> = [];
  for (let i = 0; i < startWeekday; i += 1) {
    cells.push(null);
  }
  for (let day = 1; day <= daysInMonth; day += 1) {
    const key = dateKey(viewYear, viewMonth, day);
    const entry = dayMap.get(key);
    cells.push({ key, day, hasData: Boolean(entry), uploaded: entry?.uploaded ?? false });
  }
  while (cells.length % 7 !== 0) {
    cells.push(null);
  }

  const goToPreviousMonth = () => {
    const next = new Date(viewYear, viewMonth - 1, 1);
    setViewYear(next.getFullYear());
    setViewMonth(next.getMonth());
  };

  const goToNextMonth = () => {
    const next = new Date(viewYear, viewMonth + 1, 1);
    setViewYear(next.getFullYear());
    setViewMonth(next.getMonth());
  };

  const viewingEntry = viewingDate ? dayMap.get(viewingDate) : undefined;
  const viewingShots = viewingEntry?.shots ?? [];
  const viewingUploaded = viewingEntry?.uploaded ?? false;

  useEffect(() => {
    if (!lightboxShot) {
      return undefined;
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        setLightboxShot(null);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [lightboxShot]);

  return (
    <section className="panel report-calendar-panel" aria-label="Report viewer">
      <div className="report-header">
        <div>
          <p className="report-eyebrow">Daily Screenshots</p>
          {viewingDate ? (
            <button type="button" className="calendar-back-button" onClick={() => setViewingDate(null)}>
              <span aria-hidden="true">‹</span> Back to calendar
            </button>
          ) : (
            <h2>Report Calendar</h2>
          )}
        </div>

        {viewingDate ? (
          <div className="report-header-meta">
            <strong>{formatSelectedDateLabel(viewingDate)}</strong>
            {viewingShots.length > 0 ? (
              <span className="calendar-selected-count">
                {viewingShots.length} screenshot{viewingShots.length === 1 ? '' : 's'}
              </span>
            ) : null}
            {viewingUploaded ? (
              <span className="calendar-uploaded-badge">
                <IconCheck /> Uploaded
              </span>
            ) : null}
          </div>
        ) : (
          <div className="calendar-nav">
            <button type="button" className="calendar-nav-button" onClick={goToPreviousMonth} aria-label="Previous month">
              ‹
            </button>
            <strong className="calendar-month-label">{monthLabel}</strong>
            <button type="button" className="calendar-nav-button" onClick={goToNextMonth} aria-label="Next month">
              ›
            </button>
          </div>
        )}
      </div>

      {viewingDate ? (
        <div className="calendar-detail">
          {viewingShots.length === 0 ? (
            <div className="calendar-empty-state">
              <IconImageStack />
              <p className="muted">No screenshots for this day.</p>
              {viewingDate === todayKey ? (
                <p className="calendar-empty-hint">
                  Still tracking? Today's screenshots show up here after you Stop, click Upload Report, or past midnight.
                </p>
              ) : null}
            </div>
          ) : (
            <div className="screenshot-grid">
              {viewingShots.map((shot) => (
                <figure key={shot.file} className="screenshot-card">
                  <button type="button" className="screenshot-card-trigger" onClick={() => setLightboxShot(shot)}>
                    <img src={shot.dataUrl} alt={shot.file} loading="lazy" />
                  </button>
                  <figcaption>
                    <span>{shot.capturedAt}</span>
                  </figcaption>
                </figure>
              ))}
            </div>
          )}
        </div>
      ) : (
        <div className="calendar-body">
          <div className="calendar-grid calendar-weekdays" aria-hidden="true">
            {WEEKDAY_LABELS.map((label) => (
              <span key={label} className="calendar-weekday">
                {label}
              </span>
            ))}
          </div>

          <div className="calendar-grid">
            {cells.map((cell, index) =>
              cell ? (
                <button
                  type="button"
                  key={cell.key}
                  className={[
                    'calendar-day',
                    cell.hasData ? 'calendar-day-has-data' : '',
                    cell.uploaded ? 'calendar-day-uploaded' : '',
                    cell.key === todayKey ? 'calendar-day-today' : '',
                  ]
                    .filter(Boolean)
                    .join(' ')}
                  title={cell.uploaded ? 'Uploaded' : cell.hasData ? 'Has a report - not uploaded yet' : undefined}
                  onClick={() => setViewingDate(cell.key)}
                >
                  {cell.day}
                </button>
              ) : (
                // eslint-disable-next-line react/no-array-index-key
                <span key={`pad-${index}`} className="calendar-day calendar-day-empty" aria-hidden="true" />
              ),
            )}
          </div>
        </div>
      )}

      {lightboxShot ? (
        <div className="screenshot-lightbox" onClick={() => setLightboxShot(null)}>
          <button
            type="button"
            className="screenshot-lightbox-close"
            onClick={() => setLightboxShot(null)}
            aria-label="Close"
          >
            <IconClose />
          </button>
          <img
            src={lightboxShot.dataUrl}
            alt={lightboxShot.file}
            className="screenshot-lightbox-image"
            onClick={(event) => event.stopPropagation()}
          />
          <span className="screenshot-lightbox-caption">{lightboxShot.capturedAt}</span>
        </div>
      ) : null}
    </section>
  );
}
