import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { AgentScreen } from '../AgentScreen';

describe('AgentScreen', () => {
  it('shows Pause while recording', () => {
    render(
      <AgentScreen
        elapsedSeconds={125}
        status="Recording"
        isPlaying={true}
        onPlay={() => undefined}
        onPause={() => undefined}
        onStop={() => undefined}
      />,
    );

    expect(screen.getByText('02:05')).toBeInTheDocument();
    expect(screen.getByText('Recording')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Pause' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Stop' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Play' })).not.toBeInTheDocument();
  });

  it('shows Play while paused', () => {
    render(
      <AgentScreen
        elapsedSeconds={125}
        status="Paused"
        isPlaying={false}
        onPlay={() => undefined}
        onPause={() => undefined}
        onStop={() => undefined}
      />,
    );

    expect(screen.getByText('02:05')).toBeInTheDocument();
    expect(screen.getByText('Paused')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Play' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Stop' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Pause' })).not.toBeInTheDocument();
  });
});
