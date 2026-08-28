import { act, fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../App';
import { resetDesktopApiForTests } from '../lib/desktopApi';

describe('App', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    document.title = 'Trackly';
    resetDesktopApiForTests();
  });

  it('updates the floating widget title through a play and pause session flow', async () => {
    render(<App mode="timer" />);

    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    });
    act(() => {
      vi.advanceTimersByTime(3_000);
    });
    expect(document.title).toContain('REC 00:00:03');
    expect(screen.getByText('Recording')).toBeInTheDocument();

    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Pause' }));
    });
    expect(document.title).toContain('PAUSED 00:00:03');
    expect(screen.getByText('Paused')).toBeInTheDocument();
  });

  it('continues the floating elapsed timer after pause and play without resetting to zero', async () => {
    render(<App mode="timer" />);

    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    });
    act(() => {
      vi.advanceTimersByTime(4_000);
    });
    expect(screen.getByText('00:00:04')).toBeInTheDocument();

    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Pause' }));
    });
    act(() => {
      vi.advanceTimersByTime(3_000);
    });
    expect(screen.getByText('00:00:04')).toBeInTheDocument();

    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    });
    act(() => {
      vi.advanceTimersByTime(2_000);
    });

    expect(screen.getByText('00:00:06')).toBeInTheDocument();
    expect(screen.queryByText('00:00:00')).not.toBeInTheDocument();
  });

  it('renders a compact floating timer widget in timer window mode', async () => {
    render(<App mode="timer" />);

    expect(screen.getByLabelText('Floating timer widget')).toBeInTheDocument();
    expect(screen.getByText('Ready')).toBeInTheDocument();
    expect(screen.getByText('00:00:00')).toBeInTheDocument();
    expect(screen.getByText('Daily progress')).toBeInTheDocument();
    expect(screen.getByText('0%')).toBeInTheDocument();
    expect(screen.getByText('00:00:00 / 08:00:00')).toBeInTheDocument();
    expect(screen.getByText('Upload anytime')).toBeInTheDocument();
    expect(screen.getByText(/\w{3}, \d{2} \w{3} \d{4}/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Play' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Report' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Upload Report' })).toBeEnabled();
    expect(screen.getByRole('button', { name: 'Hide' })).toBeInTheDocument();
    expect(screen.queryByText('Manifest Raw JSON')).not.toBeInTheDocument();
  });

  it('keeps the floating timer advancing while recording in fallback mode', async () => {
    render(<App mode="timer" />);

    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    });

    act(() => {
      vi.advanceTimersByTime(3_000);
    });

    expect(screen.getByText('00:00:03')).toBeInTheDocument();
    expect(screen.getByText('Recording')).toBeInTheDocument();
  });

  it('lets Upload be clicked anytime, packaging current progress on demand', async () => {
    render(<App mode="timer" />);

    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    });
    act(() => {
      vi.advanceTimersByTime(3_000);
    });

    const uploadButton = screen.getByRole('button', { name: 'Upload Report' });
    expect(uploadButton).toBeEnabled();

    await act(async () => {
      fireEvent.click(uploadButton);
    });

    expect(screen.getByText('Upload anytime')).toBeInTheDocument();
  });

  it('renders report window mode as a calendar without the timer controls section', async () => {
    render(<App mode="report" />);

    expect(screen.getByText('Report Calendar')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Close' })).not.toBeInTheDocument();
    expect(screen.queryByText('Trackly Timer')).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Play' })).not.toBeInTheDocument();
  });
});
