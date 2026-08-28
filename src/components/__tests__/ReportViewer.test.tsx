import { fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ReportViewer } from '../ReportViewer';

const previewsForAugust10 = [
  {
    sessionId: 'session-001',
    status: 'stopped',
    manifestJson: JSON.stringify({
      session_id: 'session-001',
      started_at: '2026-08-10T12:00:00Z',
      ended_at: '2026-08-10T20:00:00Z',
      recording_seconds: 28800,
      paused_seconds: 0,
    }),
    screenshots: [
      {
        file: 'screenshots/capture-0001.jpg',
        capturedAt: '2026-08-10T12:05:00Z',
        dataUrl: 'data:image/jpeg;base64,AAAA',
      },
      {
        file: 'screenshots/capture-0002.jpg',
        capturedAt: '2026-08-10T13:05:00Z',
        dataUrl: 'data:image/jpeg;base64,BBBB',
      },
    ],
    uploaded: false,
  },
];

const previewsForAugust12Uploaded = [
  {
    sessionId: 'session-002',
    status: 'stopped',
    manifestJson: JSON.stringify({
      session_id: 'session-002',
      started_at: '2026-08-12T12:00:00Z',
      ended_at: '2026-08-12T20:00:00Z',
      recording_seconds: 28800,
      paused_seconds: 0,
    }),
    screenshots: [
      {
        file: 'screenshots/capture-0003.jpg',
        capturedAt: '2026-08-12T12:05:00Z',
        dataUrl: 'data:image/jpeg;base64,CCCC',
      },
    ],
    uploaded: true,
    remotePath: 'reports/emp-local/2026-08-12/tracking.zip.age',
  },
];

describe('ReportViewer', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-08-15T09:00:00'));
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('renders the current month calendar with no day selected yet', () => {
    render(<ReportViewer previews={[]} />);

    expect(screen.getByText('Report Calendar')).toBeInTheDocument();
    expect(screen.getByText('August 2026')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Back to calendar' })).not.toBeInTheDocument();
    expect(screen.queryByText('No screenshots for this day.')).not.toBeInTheDocument();
  });

  it('marks days that have reports', () => {
    render(<ReportViewer previews={previewsForAugust10} />);

    const dayButton = screen.getByRole('button', { name: '10' });
    expect(dayButton.className).toContain('calendar-day-has-data');
    const emptyDayButton = screen.getByRole('button', { name: '11' });
    expect(emptyDayButton.className).not.toContain('calendar-day-has-data');
  });

  it('marks an uploaded day distinctly from a has-data-but-not-uploaded day', () => {
    render(<ReportViewer previews={[...previewsForAugust10, ...previewsForAugust12Uploaded]} />);

    const notUploadedDay = screen.getByRole('button', { name: '10' });
    expect(notUploadedDay.className).toContain('calendar-day-has-data');
    expect(notUploadedDay.className).not.toContain('calendar-day-uploaded');

    const uploadedDay = screen.getByRole('button', { name: '12' });
    expect(uploadedDay.className).toContain('calendar-day-has-data');
    expect(uploadedDay.className).toContain('calendar-day-uploaded');
  });

  it('shows an Uploaded badge on the detail page only for an uploaded day', () => {
    render(<ReportViewer previews={[...previewsForAugust10, ...previewsForAugust12Uploaded]} />);

    fireEvent.click(screen.getByRole('button', { name: '10' }));
    expect(screen.queryByText('Uploaded')).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Back to calendar' }));
    fireEvent.click(screen.getByRole('button', { name: '12' }));
    expect(screen.getByText('Uploaded')).toBeInTheDocument();
  });

  it('clicking a date navigates directly to its screenshot report page', () => {
    render(<ReportViewer previews={previewsForAugust10} />);

    fireEvent.click(screen.getByRole('button', { name: '10' }));

    expect(screen.getByRole('button', { name: 'Back to calendar' })).toBeInTheDocument();
    expect(screen.getByText(/10 August 2026/)).toBeInTheDocument();
    expect(screen.getByText('2 screenshots')).toBeInTheDocument();
    expect(screen.getByAltText('screenshots/capture-0001.jpg')).toBeInTheDocument();
    expect(screen.getByAltText('screenshots/capture-0002.jpg')).toBeInTheDocument();
    expect(screen.queryByText('August 2026')).not.toBeInTheDocument();
  });

  it('opens a lightbox with the full image when a screenshot is clicked, and closes it', () => {
    render(<ReportViewer previews={previewsForAugust10} />);

    fireEvent.click(screen.getByRole('button', { name: '10' }));

    const thumbnails = screen.getAllByAltText('screenshots/capture-0001.jpg');
    fireEvent.click(thumbnails[0]);

    const lightboxImages = screen.getAllByAltText('screenshots/capture-0001.jpg');
    expect(lightboxImages.length).toBe(2);

    fireEvent.click(screen.getByRole('button', { name: 'Close' }));
    expect(screen.getAllByAltText('screenshots/capture-0001.jpg')).toHaveLength(1);
  });

  it('clicking a date with no reports still navigates and shows an empty state', () => {
    render(<ReportViewer previews={previewsForAugust10} />);

    fireEvent.click(screen.getByRole('button', { name: '11' }));

    expect(screen.getByRole('button', { name: 'Back to calendar' })).toBeInTheDocument();
    expect(screen.getByText('No screenshots for this day.')).toBeInTheDocument();
  });

  it('returns to the calendar when Back to calendar is clicked', () => {
    render(<ReportViewer previews={previewsForAugust10} />);

    fireEvent.click(screen.getByRole('button', { name: '10' }));
    fireEvent.click(screen.getByRole('button', { name: 'Back to calendar' }));

    expect(screen.getByText('Report Calendar')).toBeInTheDocument();
    expect(screen.getByText('August 2026')).toBeInTheDocument();
  });

  it('navigates between months with prev/next buttons', () => {
    render(<ReportViewer previews={[]} />);

    expect(screen.getByText('August 2026')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Next month' }));
    expect(screen.getByText('September 2026')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Previous month' }));
    fireEvent.click(screen.getByRole('button', { name: 'Previous month' }));
    expect(screen.getByText('July 2026')).toBeInTheDocument();
  });

  it('never renders a Close button (native window chrome handles closing)', () => {
    render(<ReportViewer previews={[]} />);
    expect(screen.queryByRole('button', { name: 'Close' })).not.toBeInTheDocument();
  });

  it("shows a live-tracking hint on today's empty state but not on other days", () => {
    render(<ReportViewer previews={previewsForAugust10} />);

    fireEvent.click(screen.getByRole('button', { name: '11' }));
    expect(screen.queryByText(/Still tracking\?/)).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Back to calendar' }));
    fireEvent.click(screen.getByRole('button', { name: '15' }));
    expect(screen.getByText(/Still tracking\?/)).toBeInTheDocument();
  });
});
