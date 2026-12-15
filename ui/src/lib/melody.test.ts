import { describe, expect, it } from 'vitest';
import {
  MAX_MELODY_BYTES,
  MELODY_SECONDS,
  melodyKind,
  melodyProblem,
  melodyProblemKey,
  melodyVolume,
  winnerMelody,
} from './melody';
import type { Announcement, Podium, PodiumEntry } from './protocol';
import { driverRef } from './testDrivers';

const bytes = (...parts: (string | number[])[]) =>
  new Uint8Array(
    parts.flatMap((part) =>
      typeof part === 'string' ? [...part].map((char) => char.charCodeAt(0)) : part,
    ),
  );

describe('melodyKind', () => {
  it('tells MP3, Ogg and WAV files by their first bytes, as the service does', () => {
    expect(melodyKind(bytes('ID3', [4, 0, 0]))).toBe('mp3');
    expect(melodyKind(bytes([0xff, 0xfb, 0x90, 0x64]))).toBe('mp3');
    expect(melodyKind(bytes([0xff, 0xf3, 0x90, 0x64]))).toBe('mp3');
    expect(melodyKind(bytes('OggS', [0, 2]))).toBe('ogg');
    expect(melodyKind(bytes('RIFF', [0x24, 0, 0, 0], 'WAVEfmt '))).toBe('wav');
  });

  it('refuses everything else', () => {
    // MPEG layer II, AAC, a reserved MPEG version.
    expect(melodyKind(bytes([0xff, 0xfd, 0x90, 0x64]))).toBeNull();
    expect(melodyKind(bytes([0xff, 0xf1, 0x50, 0x80]))).toBeNull();
    expect(melodyKind(bytes([0xff, 0xeb, 0x90, 0x64]))).toBeNull();
    expect(melodyKind(bytes('RIFF', [0x24, 0, 0, 0], 'WEBPVP8 '))).toBeNull();
    expect(melodyKind(bytes([0xff, 0xd8, 0xff, 0xe0]))).toBeNull();
    expect(melodyKind(bytes('fLaC'))).toBeNull();
    expect(melodyKind(bytes())).toBeNull();
  });
});

describe('melodyProblem', () => {
  it('takes sound files up to 2 MB', async () => {
    expect(await melodyProblem(new Blob([bytes('OggS')]))).toBeNull();
    const largest = new Uint8Array(MAX_MELODY_BYTES);
    largest.set(bytes('ID3'));
    expect(await melodyProblem(new Blob([largest]))).toBeNull();
  });

  it('refuses larger files and other kinds', async () => {
    const larger = new Uint8Array(MAX_MELODY_BYTES + 1);
    larger.set(bytes('ID3'));
    expect(await melodyProblem(new Blob([larger]))).toBe('too_large');
    expect(await melodyProblem(new Blob(['<svg/>']))).toBe('unsupported');
    expect(melodyProblemKey('too_large')).toBe('api_error.melody_too_large');
    expect(melodyProblemKey('unsupported')).toBe('api_error.unsupported_melody');
  });
});

describe('melodyVolume', () => {
  it('plays at full volume, then fades out to nothing at 15 s', () => {
    expect(MELODY_SECONDS).toBe(15);
    expect(melodyVolume(0)).toBe(1);
    expect(melodyVolume(12)).toBe(1);
    expect(melodyVolume(13.5)).toBeCloseTo(0.5);
    expect(melodyVolume(15)).toBe(0);
    expect(melodyVolume(20)).toBe(0);
  });
});

describe('winnerMelody', () => {
  const entry = (position: number, more: Partial<PodiumEntry> = {}): PodiumEntry => ({
    position,
    lane: position - 1,
    driver: driverRef(position, `Driver ${position}`),
    team: null,
    melody: `/api/drivers/${position}/melody?v=1`,
    car: null,
    laps: 10,
    time_ms: 40_000,
    best_lap_ms: 3_900,
    disqualified: false,
    ...more,
  });
  const podium = (...entries: PodiumEntry[]): Podium => ({
    ranking: 'race',
    entries,
    track_record: null,
  });
  const raceOver: Announcement = { kind: 'race_over', winner: 0 };
  const meetingOver: Announcement = { kind: 'meeting_over', winner: driverRef(1, 'Driver 1') };

  it("plays the winner's melody at the end of a race or a race in heats", () => {
    const shown = podium(entry(1), entry(2));
    expect(winnerMelody(raceOver, shown, true)).toBe('/api/drivers/1/melody?v=1');
    expect(winnerMelody(meetingOver, shown, true)).toBe('/api/drivers/1/melody?v=1');
  });

  it('keeps the fanfare without a melody, a winner or own sounds, and for other events', () => {
    expect(winnerMelody(raceOver, podium(entry(1, { melody: null })), true)).toBeNull();
    expect(winnerMelody(raceOver, podium(entry(1)), false)).toBeNull();
    expect(winnerMelody({ kind: 'race_over', winner: null }, podium(entry(1)), true)).toBeNull();
    expect(winnerMelody(raceOver, null, true)).toBeNull();
    expect(winnerMelody({ kind: 'heat_over', heat: 0 }, podium(entry(1)), true)).toBeNull();
    expect(
      winnerMelody({ kind: 'track_record', lane: 0, time_ms: 1 }, podium(entry(1)), true),
    ).toBeNull();
  });

  it('never plays the melody of a disqualified driver', () => {
    const shown = podium(entry(1, { disqualified: true }), entry(2));
    expect(winnerMelody(raceOver, shown, true)).toBeNull();
  });
});
