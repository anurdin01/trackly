import { describe, expect, it } from 'vitest';
import { parseExportManifestSummary } from '../recorder';

describe('parseExportManifestSummary', () => {
  it('caps legacy recording totals at eight hours for daily displays', () => {
    const summary = parseExportManifestSummary(
      JSON.stringify({
        recording_seconds: 217413,
        paused_seconds: 4,
        status: 'paused',
      }),
    );

    expect(summary.recordingSeconds).toBe(8 * 60 * 60);
    expect(summary.pausedSeconds).toBe(4);
  });
});
