import { describe, expect, it } from 'vitest';
import type { Replay, Snapshot } from '../protocol';
import {
  drawsLayoutDraft,
  keepsAwake,
  mayArm,
  mayPressChaos,
  openedLink,
  speaks,
  soundAtStart,
  viewAsksMetreLaps,
  viewChangesDrivers,
  viewKeyAction,
  viewLink,
  viewRole,
  viewShowsCommands,
  viewShowsSlideshow,
  viewSwipe,
} from './preview';
import { viewFromPreset } from './route';
import { LAYOUT_DRAFT_VIEW } from './viewIds';

const snapshot = (state: string) =>
  ({
    kind: 'race',
    state,
    meeting: null,
    start_lights: null,
    chaos_switches: [],
    sensor_bounce: [],
    podium: null,
    heat_podium: null,
    evening: null,
    track: { lanes: [] },
  }) as unknown as Snapshot;

const replay = (speed = 1) => ({ result: 0, scope: 'own', speed, paused: true }) as Replay;

/** A view of race control logged in, as the frame of a preview has it: the
 * frame sends the administrator's cookie. */
const view = (preview: boolean, state = 'setup', key = 'Enter', menu = false) =>
  viewKeyAction(key, {
    menu,
    preview,
    design: 'slotpilot-tv',
    snapshot: snapshot(state),
    devices: [],
    role: 'race_control',
    waiting: { asking: false, recovery: false },
    replay: false,
    choosing: false,
    repeat: false,
  });

describe('a race view with its side menu open', () => {
  it('stops the race with the space bar and leaves every other key to the menu', () => {
    expect(view(false, 'running', ' ', true)).toEqual({ command: 'pause' });
    expect(view(false, 'paused', ' ', true)).toBeNull();
    expect(view(false, 'running', 'Escape', true)).toBeNull();
    expect(view(false, 'setup', 'Enter', true)).toBeNull();
    expect(view(false, 'running', 'ArrowRight', true)).toBeNull();
  });
});

describe('a race view as a preview, with race control logged in', () => {
  it('takes no login: nothing of race control shows or acts', () => {
    expect(viewRole(false, 'race_control')).toBe('race_control');
    expect(viewRole(true, 'race_control')).toBeNull();
    expect(viewRole(true, 'admin')).toBeNull();
  });

  it('gives no command for Enter, Space or Esc', () => {
    expect(view(false, 'setup', 'Enter')).toEqual({ command: 'start' });
    expect(view(false, 'running', ' ')).toEqual({ command: 'pause' });
    expect(view(false, 'running', 'Escape')).toEqual({ command: 'pause' });
    expect(view(false, 'paused', ' ')).toEqual({ command: 'resume' });
    expect(view(true, 'setup', 'Enter')).toBeNull();
    expect(view(true, 'running', ' ')).toBeNull();
    expect(view(true, 'running', 'Escape')).toBeNull();
    expect(view(true, 'paused', ' ')).toBeNull();
    expect(view(true, 'paused', 'Enter')).toBeNull();
  });

  it('steps to no other design with the arrow keys', () => {
    expect(view(false, 'running', 'ArrowRight')).toEqual({ step: 1 });
    expect(view(false, 'running', 'ArrowLeft')).toEqual({ step: -1 });
    expect(view(true, 'running', 'ArrowRight')).toBeNull();
    expect(view(true, 'running', 'ArrowLeft')).toBeNull();
  });

  it('steps to no other design with a swipe', () => {
    expect(viewSwipe(-200, 0, false)).toBe(1);
    expect(viewSwipe(200, 0, false)).toBe(-1);
    expect(viewSwipe(-200, 0, true)).toBeNull();
    expect(viewSwipe(200, 0, true)).toBeNull();
  });

  it('keeps no screen on, as every race view does outside a preview', () => {
    expect(keepsAwake(false)).toBe(true);
    expect(keepsAwake(true)).toBe(false);
  });

  it('calls no chaos with the chaos button or the phone', () => {
    expect(mayPressChaos(false, false)).toBe(true);
    expect(mayPressChaos(false, true)).toBe(false);
    expect(mayPressChaos(true, false)).toBe(false);
  });

  it("shows no race control's buttons", () => {
    const shown = (preview: boolean, design: string) =>
      viewShowsCommands({
        preview,
        design,
        snapshot: snapshot('setup'),
        role: 'race_control',
        replay: false,
        choosing: false,
        asking: false,
      });
    for (const design of ['slotpilot-tv', 'slotpilot-chaos', 'slotpilot-phone']) {
      expect(shown(false, design)).toBe(true);
      expect(shown(true, design)).toBe(false);
    }
  });

  it('asks for no metre laps, and neither does a replay or a display without a login', () => {
    const timeUp = {
      ...snapshot('metre_laps'),
      track: { lanes: [{ driver: { id: 1, name: 'Anna' } }] },
    } as unknown as Snapshot;
    const shown = {
      preview: false,
      design: 'slotpilot-tv',
      snapshot: timeUp,
      role: 'race_control' as const,
      replay: false,
      choosing: false,
      asking: false,
    };
    expect(viewAsksMetreLaps(shown)).toBe(true);
    for (const more of [
      { preview: true },
      { replay: true },
      { role: null },
      { design: 'slotpilot-chaos' },
      { choosing: true },
      { asking: true },
    ]) {
      expect(viewAsksMetreLaps({ ...shown, ...more }), JSON.stringify(more)).toBe(false);
    }
  });

  it('changes no drivers, nor does a replay or a view that still asks something', () => {
    const shown = {
      preview: false,
      design: 'slotpilot-tv',
      snapshot: snapshot('setup'),
      role: 'race_control' as const,
      replay: false,
      choosing: false,
      asking: false,
    };
    expect(viewChangesDrivers(shown)).toBe(true);
    for (const more of [
      { preview: true },
      { replay: true },
      { role: null },
      { choosing: true },
      { asking: true },
      { snapshot: snapshot('running') },
    ]) {
      expect(viewChangesDrivers({ ...shown, ...more }), JSON.stringify(more)).toBe(false);
    }
  });

  it('makes no sound: it never asks, never arms and never speaks or beeps', () => {
    expect(soundAtStart(true, false)).toBeNull();
    expect(soundAtStart(false, false)).toBe(false);
    expect(soundAtStart(true, true)).toBe(false);
    expect(mayArm(false)).toBe(true);
    expect(mayArm(true)).toBe(false);
    expect(speaks(true, false, null)).toBe(true);
    expect(speaks(true, false, replay())).toBe(true);
    expect(speaks(true, false, replay(4))).toBe(false);
    expect(speaks(null, false, null)).toBe(false);
    expect(speaks(true, true, null)).toBe(false);
    expect(speaks(true, true, replay())).toBe(false);
  });

  it('shows no slide show', () => {
    const idle = (preview: boolean) =>
      viewShowsSlideshow({
        preview,
        slideshow: true,
        design: 'slotpilot-tv',
        choosing: false,
        replay: false,
        snapshot: snapshot('setup'),
        recovery: false,
      });
    expect(idle(false)).toBe(true);
    expect(idle(true)).toBe(false);
  });

  it('leaves its link as it is', () => {
    const settings = { ...viewFromPreset({ design: 'tv' }), mode: 'dark' as const };
    const position = { result: 0, scope: 'own' as const, at_ms: 9_000, speed: 1, paused: true };
    expect(viewLink(false, settings, 0, position)).toBe(
      '/view/slotpilot-tv?replay=0&replay_at=9000&replay_paused=on&mode=dark',
    );
    expect(viewLink(true, settings, 0, position)).toBeNull();
    expect(viewLink(true, settings, null, null)).toBeNull();
  });

  it('leaves the address of a link by an older name as it is', () => {
    const query = '?preview=1&replay=0&replay_at=500&mode=dark';
    expect(openedLink(false, '/view/tv/', query)).toBe(`/view/slotpilot-tv${query}`);
    expect(openedLink(true, '/view/tv/', query)).toBeNull();
    expect(openedLink(false, '/view/slotpilot-tv', query)).toBeNull();
    expect(openedLink(false, '/preset/tv', '')).toBeNull();
  });
});

describe('the draft of the layout editor', () => {
  it('is drawn only in a preview of its own view', () => {
    expect(drawsLayoutDraft(true, LAYOUT_DRAFT_VIEW)).toBe(true);
    expect(drawsLayoutDraft(false, LAYOUT_DRAFT_VIEW)).toBe(false);
    expect(drawsLayoutDraft(true, 'slotpilot-tv')).toBe(false);
    expect(drawsLayoutDraft(true, 'club-layout')).toBe(false);
  });
});
