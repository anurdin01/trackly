type AgentScreenProps = {
  elapsedSeconds: number;
  status: string;
  isPlaying: boolean;
  onPlay: () => void;
  onPause: () => void;
  onStop: () => void;
};

const formatTime = (seconds: number) => {
  const minutes = Math.floor(seconds / 60).toString().padStart(2, '0');
  const remainingSeconds = Math.floor(seconds % 60).toString().padStart(2, '0');
  return `${minutes}:${remainingSeconds}`;
};

export function AgentScreen({
  elapsedSeconds,
  status,
  isPlaying,
  onPlay,
  onPause,
  onStop,
}: AgentScreenProps) {
  return (
    <section className="panel" aria-label="Agent recorder">
      <div className="timer">{formatTime(elapsedSeconds)}</div>
      <span className="badge">{status}</span>
      <div className="controls">
        {isPlaying ? (
          <button type="button" onClick={onPause}>Pause</button>
        ) : (
          <button type="button" onClick={onPlay}>Play</button>
        )}
        <button type="button" onClick={onStop}>Stop</button>
      </div>
    </section>
  );
}
