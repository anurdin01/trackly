import { act, render } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const { setWindowTimerLabel } = vi.hoisted(() => ({
  setWindowTimerLabel: vi.fn(),
}));

vi.mock('../lib/desktopApi', () => ({
  closeReportPanel: vi.fn(),
  getRecorderSnapshot: vi.fn(async () => ({
    sessionId: null,
    elapsedSeconds: 0,
    status: 'Ready',
    exports: [],
    previews: [],
  })),
  getSessionPreviews: vi.fn(async () => []),
  hideTimerWindow: vi.fn(),
  openReportPanel: vi.fn(),
  pauseRecorder: vi.fn(),
  playRecorder: vi.fn(),
  resetDesktopApiForTests: vi.fn(),
  setWindowTimerLabel,
  uploadLatestExport: vi.fn(),
}));

import { App } from '../App';

describe('App native title sync', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.clearAllMocks();
    document.title = 'Trackly';
  });

  it('keeps timer window title updates inside the webview without native title sync', async () => {
    render(<App mode="timer" />);

    await act(async () => {
      vi.advanceTimersByTime(1_000);
    });

    expect(document.title).toContain('READY 00:00:00');
    expect(setWindowTimerLabel).not.toHaveBeenCalled();
  });
});
