import { describe, expect, it } from 'vitest';
import { announcementText } from './announcements';
import { translate } from './i18n';
import { driverRef } from './testDrivers';

const names = ['Anna', 'Max'];
const name = (lane: number) => names[lane] ?? `Lane ${lane + 1}`;
const de = (event: Parameters<typeof announcementText>[0]) =>
  announcementText(event, name, (key, params) => translate('de', key, params), 'de');

describe('announcementText', () => {
  it('names the driver and the time', () => {
    expect(de({ kind: 'fastest_lap', lane: 1, time_ms: 1705 })).toBe(
      'Schnellste Runde: Max, 1.705',
    );
    expect(de({ kind: 'personal_best', lane: 0, time_ms: 2001 })).toBe(
      'Persönliche Bestzeit: Anna, 2.001',
    );
    expect(de({ kind: 'lead_change', lane: 1 })).toBe('Max übernimmt die Führung');
    expect(de({ kind: 'track_record', lane: 0, time_ms: 3456 })).toBe(
      'Streckenrekord: Anna, 3.456',
    );
    expect(de({ kind: 'final_lap', lane: 0 })).toBe('Anna: letzte Runde');
    expect(de({ kind: 'finished', lane: 0, position: 1 })).toBe('Anna im Ziel, Platz 1');
  });

  it('tells of the tires and the weather', () => {
    expect(de({ kind: 'tires_low', lane: 0, percent: 20 })).toBe('Reifen Anna: 20 %');
    expect(de({ kind: 'tires_worn', lane: 1 })).toBe('Max: Reifen abgefahren');
    expect(de({ kind: 'knockout_warning', lane: 1 })).toBe('Gefahr: Max');
    expect(de({ kind: 'knocked_out', lane: 1 })).toBe('Ausgeschieden: Max');
    expect(de({ kind: 'tires_changed', lane: 1, rain: true })).toBe(
      'Max: Reifen gewechselt, Regenreifen',
    );
    expect(de({ kind: 'tires_changed', lane: 0, rain: false })).toBe(
      'Anna: Reifen gewechselt, Slicks',
    );
    expect(de({ kind: 'rain_coming', in_ms: 30_000 })).toBe('Regen in 30 Sekunden');
    expect(de({ kind: 'rain_ending', in_ms: 29_600 })).toBe('Regen endet in 30 Sekunden');
    expect(de({ kind: 'rain_started' })).toBe('Regen: die Bahn ist nass');
    expect(de({ kind: 'rain_stopped' })).toBe('Regen vorbei: die Bahn ist trocken');
  });

  it('says practice or qualifying instead of race outside a race', () => {
    const say = (event: Parameters<typeof announcementText>[0], kind: 'practice' | 'qualifying') =>
      announcementText(
        event,
        name,
        (key, params) => translate('de', key, params),
        'de',
        undefined,
        kind,
      );
    expect(say({ kind: 'race_paused' }, 'practice')).toBe('Training unterbrochen');
    expect(say({ kind: 'race_discarded' }, 'qualifying')).toBe('Qualifying abgebrochen');
    expect(say({ kind: 'race_over', winner: null }, 'practice')).toBe('Training beendet');
    expect(say({ kind: 'race_over', winner: 1 }, 'practice')).toBe(
      'Training beendet. Platz 1: Max',
    );
    // Without a lane any more, by name.
    expect(say({ kind: 'meeting_over', winner: driverRef(3, 'Anna Berg') }, 'practice')).toBe(
      'Training beendet. Platz 1: Anna Berg',
    );
    expect(say({ kind: 'race_started' }, 'practice')).toBe('Start!');
  });

  it('calls a mini race a race', () => {
    const say = (event: Parameters<typeof announcementText>[0]) =>
      announcementText(
        event,
        name,
        (key, params) => translate('de', key, params),
        'de',
        undefined,
        'mini',
      );
    expect(say({ kind: 'race_over', winner: 1 })).toBe(de({ kind: 'race_over', winner: 1 }));
    expect(say({ kind: 'race_paused' })).toBe(de({ kind: 'race_paused' }));
  });

  it('announces qualifying in its own words', () => {
    const say = (event: Parameters<typeof announcementText>[0]) =>
      announcementText(
        event,
        name,
        (key, params) => translate('de', key, params),
        'de',
        undefined,
        'qualifying',
      );
    expect(say({ kind: 'fastest_lap', lane: 1, time_ms: 3500 })).toBe(
      'Neue Bestzeit: Max, 3.500. Vorläufig auf Pole',
    );
    expect(say({ kind: 'qualifying_run_over', lane: 0, position: 2 })).toBe(
      'Anna: Durchgang beendet, Platz 2',
    );
    expect(say({ kind: 'race_over', winner: 1 })).toBe('Qualifying beendet. Pole-Position: Max');
    expect(say({ kind: 'race_over', winner: null })).toBe('Qualifying beendet');
    // Whose drivers take turns, by their names.
    const anna = driverRef(3, 'Anna Berg');
    expect(say({ kind: 'qualifying_group_over', group: 2, leader: anna })).toBe(
      'Gruppe 2 beendet, vorn Anna Berg',
    );
    expect(say({ kind: 'qualifying_group_over', group: 1, leader: null })).toBe('Gruppe 1 beendet');
    expect(say({ kind: 'meeting_over', winner: anna })).toBe(
      'Qualifying beendet. Pole-Position: Anna Berg',
    );
    expect(say({ kind: 'meeting_over', winner: null })).toBe('Qualifying beendet');
    expect(say({ kind: 'heat_discarded', heat: 2 })).toBe('Durchgang 2 verworfen');
    const event = { kind: 'heat_discarded', heat: 2 } as const;
    const inGroups = announcementText(
      event,
      String,
      (key, params) => translate('de', key, params),
      'de',
      undefined,
      'qualifying',
      true,
    );
    expect(inGroups).toBe('Gruppe 2 verworfen');
    // Practice keeps the words of a race for best laps.
    expect(
      announcementText(
        { kind: 'fastest_lap', lane: 1, time_ms: 3500 },
        name,
        (key, params) => translate('de', key, params),
        'de',
        undefined,
        'practice',
      ),
    ).toBe('Schnellste Runde: Max, 3.500');
  });

  it('announces a discarded heat', () => {
    expect(de({ kind: 'heat_discarded', heat: 2 })).toBe('Lauf 2 verworfen');
  });

  it('announces the race itself', () => {
    expect(de({ kind: 'race_started' })).toBe('Start!');
    expect(de({ kind: 'to_start_positions' })).toBe('Fahrer zur Startposition');
    expect(de({ kind: 'best_start', lane: 0, reaction_ms: 312 })).toBe(
      'Bester Start: Anna, 0.312 s',
    );
    expect(de({ kind: 'lane_go', lane: 0 })).toBe('Spur 1 frei: Anna');
    expect(de({ kind: 'time_up' })).toBe('Die Zeit ist abgelaufen');
    expect(de({ kind: 'race_over', winner: 0 })).toBe('Rennen beendet. Sieger: Anna');
    expect(de({ kind: 'race_over', winner: null })).toBe('Rennen beendet');
  });

  it('announces the heats of a race in heats and the overall winner', () => {
    const anna = driverRef(3, 'Anna Berg');
    expect(de({ kind: 'heat_over', heat: 2 })).toBe('Lauf 2 beendet');
    expect(de({ kind: 'meeting_over', winner: anna })).toBe('Rennen beendet. Sieger: Anna Berg');
    expect(de({ kind: 'meeting_over', winner: null })).toBe('Rennen beendet');
  });

  it('announces a false start', () => {
    expect(de({ kind: 'false_start', lane: 1, aborted: true })).toBe(
      'Fehlstart: Max. Start abgebrochen',
    );
    expect(de({ kind: 'false_start', lane: 0, aborted: false })).toBe('Fehlstart: Anna');
  });

  it('names who pressed their chaos button', () => {
    expect(de({ kind: 'chaos_called', lane: 1 })).toBe('Chaos: Max');
    // Who drives on the lane, not whose lane it is.
    expect(de({ kind: 'chaos_called', lane: 1, rows: [0] })).toBe('Chaos: Anna');
    expect(de({ kind: 'chaos_called', lane: null })).toBe('Chaos!');
    expect(de({ kind: 'connection_lost' })).toBe('Verbindung zur Zentrale verloren');
  });

  it('names everyone who shares the chaos button', () => {
    const drivers = ['Anna', 'Ben', 'Carla'];
    const say = (language: 'de' | 'en', lanes: number[]) =>
      announcementText(
        { kind: 'chaos_called', lane: lanes[0], lanes },
        (lane) => drivers[lane],
        (key, params) => translate(language, key, params),
        language,
      );
    expect(say('de', [0, 1])).toBe('Chaos: Anna und Ben');
    expect(say('de', [0, 1, 2])).toBe('Chaos: Anna, Ben und Carla');
    expect(say('en', [0, 1])).toBe('Chaos: Anna and Ben');
    expect(say('en', [0, 1, 2])).toBe('Chaos: Anna, Ben, and Carla');
  });

  it('does not show every lap', () => {
    expect(de({ kind: 'lap_completed', lane: 0, lap: 3, time_ms: 1800 })).toBeNull();
  });

  it('names the penalty and who got it', () => {
    expect(de({ kind: 'penalty', lane: 0, penalty: { kind: 'time', time_ms: 5_000 } })).toBe(
      'Strafe für Anna: 5 Sekunden Zeitstrafe',
    );
    expect(de({ kind: 'penalty', lane: 1, penalty: { kind: 'stop_and_go' } })).toBe(
      'Strafe für Max: Stop and Go',
    );
    expect(de({ kind: 'stop_and_go_served', lane: 1 })).toBe('Max hat das Stop and Go abgesessen');
  });
});
