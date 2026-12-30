/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ViewApi, ViewHandle, ViewModule } from './viewApi';
import { defaultView, viewEntry, type ViewEntry } from './directory';
import { hasRainEffect } from './rain';
import { hasSlideshow } from './slideshow';
import { stepDesign } from './switch';
import { builtinViewId, builtinViewNames, type BuiltinViewName } from './viewIds';
import { builtinLayout } from '../blockLayouts/builtin';
import { lanesChangeable, phoneLanes } from './phone';
import {
  replayBarStays,
  roomAbove,
  roomBelow,
  heardLog,
  laneChoiceOf,
  LOG_LENGTH,
  shownDesign,
  shownEntry,
  shownScreen,
  viewSource,
  viewRoom,
  ViewHosting,
  type FrameScreen,
  type ResultShown,
  type ScreenInput,
} from './host';

/** The frame's choice of a screen as ViewPage.svelte made it by the view's
 * name before the frame asked the directory: the order of its if-chain and
 * the condition of the commands overlay, word for word. The bracket's own
 * view and the chaos button are the view itself. */
function before(
  name: BuiltinViewName,
  shown: Omit<ScreenInput, 'entry'>,
): { screen: FrameScreen; overlay: boolean } {
  const chaos = name === 'chaos';
  const bracket = name === 'bracket';
  const { snapshot, choosing, result, slide, idle, lanes, commands } = shown;
  let screen: FrameScreen;
  if (!snapshot) screen = 'message';
  else if (choosing) screen = 'pick';
  else if (chaos) screen = 'view';
  else if (bracket) screen = 'view';
  else if (result === 'bracket') screen = 'bracket';
  else if (result === 'evening') screen = 'evening';
  else if (result === 'day') screen = 'day';
  else if (slide && idle) screen = 'slideshow';
  else if (lanes === 0) screen = 'no_lanes';
  else if (result === 'winner' || result === 'heat') screen = 'result';
  else screen = 'view';
  const overlay =
    commands &&
    !chaos &&
    !bracket &&
    result !== 'bracket' &&
    result !== 'evening' &&
    result !== 'day' &&
    !(slide && idle) &&
    !(result !== null && lanes > 0);
  return { screen, overlay };
}

const results: ResultShown[] = [null, 'winner', 'heat', 'bracket', 'evening', 'day'];
const flags = [false, true];

/** Every state the frame can be in: race control's commands show only with
 * a snapshot and never while the lanes are being chosen. */
function* states(): Generator<Omit<ScreenInput, 'entry'>> {
  for (const snapshot of flags)
    for (const choosing of flags)
      for (const result of results)
        for (const slide of flags)
          for (const idle of flags)
            for (const lanes of [0, 1, 4])
              for (const commands of flags) {
                if (commands && (!snapshot || choosing)) continue;
                yield { snapshot, choosing, result, slide, idle, lanes, commands };
              }
}

const entryOf = (name: BuiltinViewName) => viewEntry(builtinViewId(name))!;

describe('shownScreen', () => {
  it('picks the screen and the overlay as the frame did by the names of the views', () => {
    for (const name of builtinViewNames) {
      for (const state of states()) {
        expect(
          shownScreen({ ...state, entry: entryOf(name) }),
          `${name} ${JSON.stringify(state)}`,
        ).toEqual(before(name, state));
      }
    }
  });

  const racing = {
    snapshot: true,
    choosing: false,
    result: null,
    slide: false,
    idle: false,
    lanes: 4,
    commands: false,
  } satisfies Omit<ScreenInput, 'entry'>;

  it('says that the connection is lost before anything else', () => {
    expect(
      shownScreen({ ...racing, snapshot: false, choosing: true, entry: entryOf('phone') }),
    ).toEqual({ screen: 'message', overlay: false });
  });

  it('shows the lane choice before the view and every screen of the frame', () => {
    expect(
      shownScreen({ ...racing, choosing: true, result: 'winner', entry: entryOf('phone') }),
    ).toEqual({ screen: 'pick', overlay: false });
  });

  it('never covers the chaos button and the bracket with a screen of the frame', () => {
    for (const name of ['chaos', 'bracket'] as const) {
      for (const result of results) {
        expect(
          shownScreen({
            ...racing,
            result,
            slide: true,
            idle: true,
            lanes: 0,
            commands: true,
            entry: entryOf(name),
          }),
        ).toEqual({ screen: 'view', overlay: false });
      }
    }
  });

  it('covers the other views with the results, the slide show and the lack of lanes in this order', () => {
    const tv = entryOf('tv');
    const all = { ...racing, slide: true, idle: true, lanes: 0, entry: tv };
    expect(shownScreen({ ...all, result: 'bracket' }).screen).toBe('bracket');
    expect(shownScreen({ ...all, result: 'evening' }).screen).toBe('evening');
    expect(shownScreen({ ...all, result: 'day' }).screen).toBe('day');
    expect(shownScreen({ ...all, result: 'winner' }).screen).toBe('slideshow');
    expect(shownScreen({ ...all, result: 'winner', idle: false }).screen).toBe('no_lanes');
    expect(shownScreen({ ...all, result: 'heat', slide: false, lanes: 2 }).screen).toBe('result');
    expect(shownScreen({ ...all, result: null, slide: false, lanes: 2 }).screen).toBe('view');
  });

  it('shows the slide show only with a slide while idle', () => {
    const tv = entryOf('tv');
    expect(shownScreen({ ...racing, slide: true, entry: tv }).screen).toBe('view');
    expect(shownScreen({ ...racing, idle: true, entry: tv }).screen).toBe('view');
    expect(shownScreen({ ...racing, slide: true, idle: true, entry: tv }).screen).toBe('slideshow');
  });

  it('lays the commands over the view and over the lack of lanes, never over a screen with a footer', () => {
    const tv = entryOf('tv');
    const phone = entryOf('phone');
    const commands = { ...racing, commands: true };
    expect(shownScreen({ ...commands, entry: tv }).overlay).toBe(true);
    expect(shownScreen({ ...commands, entry: phone }).overlay).toBe(true);
    expect(shownScreen({ ...commands, lanes: 0, result: 'winner', entry: tv })).toEqual({
      screen: 'no_lanes',
      overlay: true,
    });
    expect(shownScreen({ ...commands, result: 'winner', entry: tv })).toEqual({
      screen: 'result',
      overlay: false,
    });
    expect(shownScreen({ ...commands, slide: true, idle: true, entry: tv }).overlay).toBe(false);
  });

  it('lays no commands over a layout that has them in a block of its own', () => {
    const layout = { covered: true, controls: 'block' } as const;
    const commands = { ...racing, commands: true };
    expect(shownScreen({ ...commands, entry: layout })).toEqual({ screen: 'view', overlay: false });
    expect(shownScreen({ ...commands, lanes: 0, entry: layout })).toEqual({
      screen: 'no_lanes',
      overlay: false,
    });
  });
});

describe('viewSource', () => {
  it('tells the race from a replay and from the sample race', () => {
    expect(viewSource(null)).toBe('live');
    expect(viewSource({ result: 12 })).toBe('replay');
    expect(viewSource({ result: 0 })).toBe('sample');
  });
});

/** A target element as far as the host touches it. */
function fakeTarget() {
  return { replaceChildren: vi.fn() } as unknown as HTMLElement & {
    replaceChildren: ReturnType<typeof vi.fn>;
  };
}

/** A view module that records its calls in `calls`. */
function fakeModule(
  name: string,
  calls: string[],
  fail: { mount?: boolean; unmount?: boolean } = {},
) {
  const module: ViewModule = {
    mount(): ViewHandle {
      calls.push(`mount ${name}`);
      if (fail.mount) throw new Error(`${name} cannot mount`);
      return {
        unmount() {
          calls.push(`unmount ${name}`);
          if (fail.unmount) throw new Error(`${name} cannot unmount`);
        },
      };
    },
  };
  return module;
}

const view = {} as ViewApi;

describe('ViewHosting', () => {
  afterEach(() => vi.restoreAllMocks());

  it('mounts a view in its target with the interface', () => {
    const target = fakeTarget();
    const mount = vi.fn(() => ({ unmount() {} }));
    const host = new ViewHosting(target);
    host.show({ mount }, view);
    expect(mount).toHaveBeenCalledWith(target, view);
    expect(host.state).toBe('mounted');
  });

  it('unmounts the view before it mounts the next, and never mounts one twice', () => {
    const calls: string[] = [];
    const host = new ViewHosting(fakeTarget());
    const tv = fakeModule('tv', calls);
    const tower = fakeModule('tower', calls);
    host.show(tv, view);
    host.show(tv, view);
    host.show(tower, view);
    host.show(tower, view);
    host.clear();
    host.clear();
    expect(calls).toEqual(['mount tv', 'unmount tv', 'mount tower', 'unmount tower']);
    expect(host.state).toBe('empty');
  });

  it('mounts again after it was cleared', () => {
    const calls: string[] = [];
    const host = new ViewHosting(fakeTarget());
    const tv = fakeModule('tv', calls);
    host.show(tv, view);
    host.clear();
    host.show(tv, view);
    expect(calls).toEqual(['mount tv', 'unmount tv', 'mount tv']);
  });

  it('mounts the same view again for another interface', () => {
    const calls: string[] = [];
    const host = new ViewHosting(fakeTarget());
    const tv = fakeModule('tv', calls);
    host.show(tv, view);
    host.show(tv, {} as ViewApi);
    expect(calls).toEqual(['mount tv', 'unmount tv', 'mount tv']);
  });

  it('fails a view whose mount throws, empties its target and tries again only for a change', () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    const calls: string[] = [];
    const states: string[] = [];
    const target = fakeTarget();
    const host = new ViewHosting(target, (state) => states.push(state));
    const broken = fakeModule('broken', calls, { mount: true });
    host.show(broken, view);
    expect(host.state).toBe('failed');
    expect(error).toHaveBeenCalledTimes(1);
    expect(target.replaceChildren).toHaveBeenCalledTimes(1);
    host.show(broken, view);
    expect(calls).toEqual(['mount broken']);
    // Nothing is mounted, so nothing is unmounted.
    host.show(fakeModule('tv', calls), view);
    expect(calls).toEqual(['mount broken', 'mount tv']);
    expect(host.state).toBe('mounted');
    expect(states).toEqual(['failed', 'empty', 'mounted']);
    host.clear();
    host.show(broken, view);
    expect(calls).toEqual(['mount broken', 'mount tv', 'unmount tv', 'mount broken']);
  });

  it('mounts the next view also when the last one fails to unmount', () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    const calls: string[] = [];
    const target = fakeTarget();
    const host = new ViewHosting(target);
    host.show(fakeModule('stuck', calls, { unmount: true }), view);
    host.show(fakeModule('tv', calls), view);
    expect(calls).toEqual(['mount stuck', 'unmount stuck', 'mount tv']);
    expect(host.state).toBe('mounted');
    expect(error).toHaveBeenCalledTimes(1);
    // What the stuck view left goes before the next is mounted.
    expect(target.replaceChildren).toHaveBeenCalledTimes(1);
  });

  it('is empty after a view failed to unmount when cleared', () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const calls: string[] = [];
    const host = new ViewHosting(fakeTarget());
    host.show(fakeModule('stuck', calls, { unmount: true }), view);
    host.clear();
    expect(host.state).toBe('empty');
    host.clear();
    expect(calls).toEqual(['mount stuck', 'unmount stuck']);
  });
});

describe('heardLog', () => {
  const entry = (id: number) => ({ id, at_ms: id * 1_000, text: `event ${id}` });

  it('puts the new entries first and keeps at most twelve', () => {
    const log = [entry(1), entry(0)];
    expect(heardLog(log, { anew: false, entries: [entry(2), entry(3)] })).toEqual([
      entry(3),
      entry(2),
      entry(1),
      entry(0),
    ]);
    const full = Array.from({ length: LOG_LENGTH }, (_, index) => entry(LOG_LENGTH - 1 - index));
    const next = heardLog(full, { anew: false, entries: [entry(LOG_LENGTH)] });
    expect(next).toHaveLength(LOG_LENGTH);
    expect(next[0]).toEqual(entry(LOG_LENGTH));
    expect(LOG_LENGTH).toBe(12);
  });

  it('empties the log when a race starts anew', () => {
    const log = [entry(1), entry(0)];
    expect(heardLog(log, { anew: true, entries: [] })).toEqual([]);
    expect(heardLog(log, { anew: true, entries: [entry(2)] })).toEqual([entry(2)]);
  });

  it('keeps the very log when nothing new came, so that no view hears of a change', () => {
    const log = [entry(0)];
    expect(heardLog(log, { anew: false, entries: [] })).toBe(log);
    const empty: ReturnType<typeof entry>[] = [];
    expect(heardLog(empty, { anew: true, entries: [] })).toBe(empty);
  });
});

describe('laneChoiceOf', () => {
  /** The frame's lane choice as ViewPage.svelte made it by the view's name
   * before it asked the directory. */
  function before(
    name: BuiltinViewName,
    link: number[] | null,
    remembered: string | null,
    preview: boolean,
    picking: boolean,
  ) {
    const phone = name === 'phone';
    const phoneChoice = phoneLanes(link, preview ? 'all' : remembered);
    const changeLanes = !preview && lanesChangeable(phoneChoice);
    return {
      choosing: phone && (picking || phoneChoice === null),
      lanes: phone ? (phoneChoice?.lanes ?? null) : link,
      canChoose: phone && changeLanes,
    };
  }

  it('chooses the lanes as the frame did by the names of the views', () => {
    for (const name of builtinViewNames) {
      for (const link of [null, [0, 2]])
        for (const remembered of [null, 'all', '2', 'nonsense'])
          for (const preview of flags)
            for (const picking of flags) {
              const choice = laneChoiceOf(entryOf(name), link, remembered, preview, picking);
              expect(
                { choosing: choice.choosing, lanes: choice.lanes, canChoose: choice.canChoose },
                `${name} ${JSON.stringify({ link, remembered, preview, picking })}`,
              ).toEqual(before(name, link, remembered, preview, picking));
            }
    }
  });

  const phone = entryOf('phone');

  it('lets the driver choose only on a view that picks its lanes', () => {
    expect(laneChoiceOf(phone, null, '1', false, false).canChoose).toBe(true);
    for (const name of builtinViewNames.filter((each) => each !== 'phone')) {
      expect(laneChoiceOf(entryOf(name), null, '1', false, false).canChoose, name).toBe(false);
    }
  });

  it('lets no one choose in a preview, which shows all lanes and asks for none', () => {
    expect(laneChoiceOf(phone, null, null, true, false)).toMatchObject({
      choosing: false,
      lanes: null,
      canChoose: false,
    });
  });

  it('lets no one choose other lanes than those of the link', () => {
    expect(laneChoiceOf(phone, [1], '0', false, false)).toMatchObject({
      choosing: false,
      lanes: [1],
      canChoose: false,
    });
  });

  it('asks for the lanes without a choice, and while the driver picks', () => {
    expect(laneChoiceOf(phone, null, null, false, false).choosing).toBe(true);
    expect(laneChoiceOf(phone, null, '1,2', false, true).choosing).toBe(true);
    expect(laneChoiceOf(phone, null, '1,2', false, false)).toMatchObject({
      choosing: false,
      lanes: [0, 1],
      canChoose: true,
      choice: { lanes: [0, 1], fixed: false },
    });
  });

  it('shows the lanes of the link as they are on other views', () => {
    const link = [0, 3];
    expect(laneChoiceOf(entryOf('tv'), link, null, false, true)).toEqual({
      choosing: false,
      lanes: link,
      canChoose: false,
      choice: null,
    });
    expect(laneChoiceOf(entryOf('tv'), link, null, false, true).lanes).toBe(link);
  });
});

/** A module loaded later: `resolve` or `reject` the load by hand. */
function deferredModule() {
  let resolve!: (module: ViewModule) => void;
  let reject!: (error: unknown) => void;
  const load = vi.fn(
    (_view: ViewApi) =>
      new Promise<ViewModule>((yes, no) => {
        resolve = yes;
        reject = no;
      }),
  );
  return {
    module: { load },
    resolve: (m: ViewModule) => resolve(m),
    reject: (e: unknown) => reject(e),
  };
}

describe('ViewHosting with a module loaded later', () => {
  afterEach(() => vi.restoreAllMocks());

  it('loads it with the interface and mounts it once it came', async () => {
    const calls: string[] = [];
    const target = fakeTarget();
    const host = new ViewHosting(target);
    const later = deferredModule();
    host.show(later.module, view);
    expect(later.module.load).toHaveBeenCalledWith(view);
    expect(host.state).toBe('empty');
    // Shown again while it loads: loaded once.
    host.show(later.module, view);
    expect(later.module.load).toHaveBeenCalledTimes(1);
    later.resolve(fakeModule('board', calls));
    await Promise.resolve();
    await Promise.resolve();
    expect(calls).toEqual(['mount board']);
    expect(host.state).toBe('mounted');
    host.clear();
    expect(calls).toEqual(['mount board', 'unmount board']);
  });

  it('fails one that cannot be loaded, and tries again only for a change', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    const states: string[] = [];
    const host = new ViewHosting(fakeTarget(), (state) => states.push(state));
    const later = deferredModule();
    host.show(later.module, view);
    later.reject(new Error('no such module'));
    await Promise.resolve();
    await Promise.resolve();
    expect(host.state).toBe('failed');
    expect(error).toHaveBeenCalledTimes(1);
    host.show(later.module, view);
    expect(later.module.load).toHaveBeenCalledTimes(1);
    host.clear();
    host.show(later.module, view);
    expect(later.module.load).toHaveBeenCalledTimes(2);
    expect(states).toEqual(['failed', 'empty']);
  });

  it('fails one whose mount throws once it came', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const calls: string[] = [];
    const target = fakeTarget();
    const host = new ViewHosting(target);
    const later = deferredModule();
    host.show(later.module, view);
    later.resolve(fakeModule('broken', calls, { mount: true }));
    await Promise.resolve();
    await Promise.resolve();
    expect(host.state).toBe('failed');
    expect(target.replaceChildren).toHaveBeenCalledTimes(1);
  });

  it('never mounts what came after another was shown or it was cleared', async () => {
    const calls: string[] = [];
    const host = new ViewHosting(fakeTarget());
    const first = deferredModule();
    host.show(first.module, view);
    host.show(fakeModule('tv', calls), view);
    first.resolve(fakeModule('late', calls));
    const second = deferredModule();
    host.clear();
    host.show(second.module, view);
    host.clear();
    second.reject(new Error('gone'));
    await Promise.resolve();
    await Promise.resolve();
    expect(calls).toEqual(['mount tv', 'unmount tv']);
    expect(host.state).toBe('empty');
  });
});

describe('shownEntry', () => {
  const tv = builtinViewId('tv');

  it('is the entry of the design named', () => {
    expect(shownEntry(builtinViewId('sport'), null)).toBe(viewEntry(builtinViewId('sport')));
  });

  it('is the draft of the layout editor, while there is one', () => {
    const draft = { ...defaultView(), id: 'draft' } as ViewEntry;
    expect(shownEntry(builtinViewId('sport'), draft)).toBe(draft);
  });

  it('is the TV big screen for a layout switched off or deleted', () => {
    expect(shownEntry('gone-layout', null)).toBe(viewEntry(tv));
  });

  it('answers for a layout gone as the TV big screen does, by its id', () => {
    const id = shownEntry('gone-layout', null).id;
    expect(hasSlideshow(id)).toBe(hasSlideshow(tv));
    expect(hasRainEffect(id)).toBe(hasRainEffect(tv));
    // The arrow keys and swipes step on from the screen shown.
    expect(stepDesign(id, 1)).toBe(stepDesign(tv, 1));
    expect(stepDesign(id, 1)).not.toBe(id);
  });
});

describe('shownDesign', () => {
  it('is the id of the entry shown, the TV big screen for a layout gone', () => {
    const entry = shownEntry('gone-layout', null);
    expect(shownDesign('gone-layout', false, entry)).toBe(builtinViewId('tv'));
  });

  it("is the link's id while that view is pending: it waits, and steps nowhere", () => {
    const entry = shownEntry('club/tv', null);
    expect(shownDesign('club/tv', true, entry)).toBe('club/tv');
    expect(stepDesign(shownDesign('club/tv', true, entry), 1)).toBe('club/tv');
  });
});

describe('roomAbove', () => {
  it('holds what stands at the top and a gap below it, and is nothing without', () => {
    expect(roomAbove(0)).toBe(0);
    expect(roomAbove(88)).toBe(96);
  });
});

describe('replayBarStays', () => {
  it('is so for the own replay of a display and while a replay on every display is paused', () => {
    expect(replayBarStays({ scope: 'own', paused: false })).toBe(true);
    expect(replayBarStays({ scope: 'own', paused: true })).toBe(true);
    expect(replayBarStays({ scope: 'all', paused: true })).toBe(true);
  });

  it('is not so for the bar that comes with the mouse', () => {
    expect(replayBarStays({ scope: 'all', paused: false })).toBe(false);
  });
});

describe('roomBelow', () => {
  it('is nothing while race control has no buttons over the view', () => {
    expect(roomBelow(0)).toBe(0);
  });

  it('holds the buttons, their distance from below and a gap above them', () => {
    expect(roomBelow(98)).toBe(122);
  });

  const css = readFileSync(new URL('../../views/layoutRoots.css', import.meta.url), 'utf8');

  it('is left free by every view built in that is a stack of blocks, as the room above it', () => {
    for (const name of builtinViewNames) {
      const root = builtinLayout(name)?.root;
      if (root === undefined) continue;
      const rule = css.slice(css.indexOf(`\n.${root} {`)).split('}')[0];
      expect(rule, name).toMatch(/padding-top: max\(.+, var\(--room-above, 0px\)\);/);
      expect(rule, name).toMatch(/padding-bottom: max\(.+, var\(--room-below, 0px\)\);/);
    }
  });

  it('tells the cockpit what both take from its cards beyond its margins', () => {
    const rule = css.slice(css.indexOf('\n.cockpit {')).split('}')[0].replaceAll(/\s+/g, ' ');
    expect(rule).toContain(
      '--room-over: calc( max(min(2vw, 2vh), var(--room-above, 0px)) + ' +
        'max(min(2vw, 2vh), var(--room-below, 0px)) - 2 * min(2vw, 2vh) );',
    );
  });
});

describe('the room of a layout of a package', () => {
  it('ends above the buttons', () => {
    const view = readFileSync(new URL('../../views/LayoutView.svelte', import.meta.url), 'utf8');
    const rule = view.slice(view.indexOf('\n  .layout {')).split('}')[0];
    expect(rule).toContain('border-bottom: var(--room-below, 0px) solid transparent;');
  });
});

describe('the room of the result screens', () => {
  it('is theirs as the views', () => {
    const frame = readFileSync(new URL('../../views/ResultFrame.svelte', import.meta.url), 'utf8');
    const rule = frame.slice(frame.indexOf('\n  .screen {')).split('}')[0];
    expect(rule).toMatch(/padding-top: max\(.+, var\(--room-above, 0px\)\);/);
    expect(rule).toMatch(/padding-bottom: max\(.+, var\(--room-below, 0px\)\);/);
  });
});

describe('viewRoom', () => {
  const none = { top: 0, bottom: 0 };
  const over = { above: 0, below: 0, starting: false };

  it('is nothing with nothing over the view', () => {
    expect(viewRoom({ top: 96, bottom: 122 }, over)).toEqual(none);
  });

  it('is left for the lamps of a pause and for the buttons, together where both show', () => {
    expect(viewRoom(none, { ...over, above: 88 })).toEqual({ top: 96, bottom: 0 });
    expect(viewRoom(none, { ...over, above: 88, below: 98 })).toEqual({
      top: 96,
      bottom: 122,
    });
  });

  it('stays as it is from the countdown until the lights are off', () => {
    // From setup with race control's buttons, which go at green.
    const setup = viewRoom(none, { ...over, below: 98 });
    const counting = viewRoom(setup, { ...over, below: 100, starting: true });
    expect(counting).toEqual(setup);
    expect(viewRoom(counting, { ...over, starting: true })).toEqual(setup);
    expect(viewRoom(counting, over)).toEqual(none);
    // Out of a pause.
    const paused = { top: 96, bottom: 0 };
    expect(viewRoom(paused, { ...over, starting: true })).toEqual(paused);
  });

  it('never moves a display without buttons at a start', () => {
    expect(viewRoom(none, { ...over, starting: true })).toEqual(none);
  });

  it('is taken once for what shows by a view opened in the countdown', () => {
    const replayed = viewRoom(none, { above: 52, below: 66, starting: true });
    expect(replayed).toEqual({ top: 60, bottom: 90 });
    expect(viewRoom(replayed, { above: 52, below: 66, starting: false })).toEqual(replayed);
    const opened = viewRoom(none, { ...over, below: 98, starting: true });
    expect(opened).toEqual({ top: 0, bottom: 122 });
    expect(viewRoom(opened, { ...over, starting: true })).toEqual(opened);
  });
});
