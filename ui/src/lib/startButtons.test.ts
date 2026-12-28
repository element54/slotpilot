import { describe, expect, it } from 'vitest';
import type { LoggedCommand } from './api';
import { announcementText } from './announcements';
import { translate, type Language } from './i18n';
import { actionText, START_REFUSALS } from './startButtons';

const tIn =
  (language: Language) =>
  (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
    translate(language, key, params);
const t = tIn('en');

function command(change: Partial<LoggedCommand> = {}): LoggedCommand {
  return {
    by: null,
    action: 'start',
    run: {
      id: null,
      result: null,
      kind: 'race',
      mini: false,
      heat: null,
      started_at: null,
      track: 'Home',
      race_profile: 'Ten laps',
      name: null,
    },
    lane: null,
    driver: null,
    team: null,
    penalty: null,
    correction: null,
    button: null,
    ...change,
  };
}

describe('actionText', () => {
  it('names the action alone without a button', () => {
    expect(actionText(command(), t)).toBe('Started');
    expect(actionText(command({ button: undefined }), t)).toBe('Started');
  });

  it('names the start button that started or resumed', () => {
    const button = { device: 'Main', input: 9, refused: null };
    expect(actionText(command({ button }), t)).toBe('Started by button (Main · input 9)');
    expect(actionText(command({ action: 'resume', button }), t)).toBe(
      'Resumed by button (Main · input 9)',
    );
    expect(
      actionText(command({ button: { ...button, device: 'Simulator', input: null } }), t),
    ).toBe('Started by button (Simulator)');
    expect(actionText(command({ button }), tIn('de'))).toBe(
      'Gestartet per Taster (Main · Eingang 9)',
    );
  });

  it('names the lanes not ready when race control started anyway', () => {
    expect(actionText(command({ not_ready: [2] }), t)).toBe('Started anyway (lane 2 not ready)');
    expect(actionText(command({ not_ready: [1, 3] }), t)).toBe(
      'Started anyway (lanes 1, 3 not ready)',
    );
    expect(actionText(command({ not_ready: [1, 3] }), tIn('de'))).toBe(
      'Gestartet, obwohl nicht bereit (Spuren 1, 3)',
    );
  });

  it('tells why a press was refused', () => {
    const button = { device: 'Desk', input: 3, refused: 'not_connected' as const };
    expect(actionText(command({ button }), t)).toBe(
      'Start by button refused: a device is not ready (Desk · input 3)',
    );
  });
});

describe('the announcement of a refused start', () => {
  it('says why in every language, for every reason', () => {
    const name = () => '';
    expect(announcementText({ kind: 'start_refused', reason: 'run_over' }, name, t, 'en')).toBe(
      'No start: the run is over',
    );
    expect(
      announcementText({ kind: 'start_refused', reason: 'chaos_switch_on' }, name, tIn('de'), 'de'),
    ).toBe('Kein Start: ein Chaos-Schalter ist an');
    for (const language of ['en', 'de'] as const) {
      for (const reason of START_REFUSALS) {
        const text = announcementText(
          { kind: 'start_refused', reason },
          name,
          tIn(language),
          language,
        );
        expect(text).not.toContain('start_refused.');
      }
    }
  });
});
