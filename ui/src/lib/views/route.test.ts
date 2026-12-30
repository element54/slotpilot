import { afterEach, describe, expect, it } from 'vitest';
import {
  canonicalViewAddress,
  chooserDraft,
  formatLanes,
  parseLanes,
  parseRoute,
  presetUrl,
  presetSettings,
  resolvePending,
  resolveRoute,
  showsLogo,
  toggleLane,
  viewFromPreset,
  viewPath,
  viewUrl,
  replayViewUrl,
  type ViewSettings,
} from './route';
import { defaultView, registerPackageEntries, replayEntries, viewEntries } from './directory';
import { starterLayout } from '../blockLayouts/format';
import type { LayoutDetail } from '../api';

/** The ids of the views of the directory, in its order. */
const viewIds = viewEntries().map((entry) => entry.id);
import { LAYOUT_DRAFT_VIEW, aliasedViewNames, builtinViewId, builtinViewNames } from './viewIds';
import { defaultSay } from './say';
import { defaultTones } from './signals';
import { stepDesign } from './switch';

/** What a link sets about sound when it says nothing about it. */
const quiet = {
  sound: false,
  say: [...defaultSay],
  tones: [...defaultTones],
  speed: 'scale' as const,
  winner: true,
  startLights: true,
  controls: true,
  logo: true,
  ownSounds: true,
  slideshow: true,
  rain: true,
  ghost: 'off' as const,
  options: {},
  pending: false,
};

describe('parseLanes', () => {
  it('reads lanes counted from 1 as indices counted from 0', () => {
    expect(parseLanes('1,3')).toEqual([0, 2]);
  });

  it('sorts, drops duplicates and ignores what is not a lane', () => {
    expect(parseLanes('4, 2,x,2,0,17,-1,1.5,')).toEqual([1, 3]);
  });

  it('means all lanes when nothing valid is given', () => {
    expect(parseLanes(null)).toBeNull();
    expect(parseLanes('')).toBeNull();
    expect(parseLanes('x,0')).toBeNull();
  });

  it('accepts every lane a track may have, up to 16', () => {
    expect(parseLanes('1,2,3,4,5,6,7,8')).toEqual([0, 1, 2, 3, 4, 5, 6, 7]);
    expect(parseLanes('9,16')).toEqual([8, 15]);
    expect(parseLanes('17')).toBeNull();
  });
});

describe('formatLanes', () => {
  it('writes lanes counted from 1', () => {
    expect(formatLanes([2, 0])).toBe('1,3');
  });
});

describe('parseRoute', () => {
  it('opens the guests’ sign-up page with the key of its link', () => {
    expect(parseRoute('/signup', '?key=abc')).toEqual({ page: 'signup', key: 'abc' });
    expect(parseRoute('/signup/', '')).toEqual({ page: 'signup', key: null });
    expect(parseRoute('/signup/x', '')).toEqual({ page: 'control' });
  });

  it('shows race control without a view', () => {
    expect(parseRoute('/', '')).toEqual({ page: 'control' });
    expect(parseRoute('/results', '?foo=1')).toEqual({ page: 'control' });
    expect(parseRoute('/', '?view=tv')).toEqual({ page: 'control' });
    // A view's id is one part of the path, or two for a view of a package.
    expect(parseRoute('/view/club/tv/more', '')).toEqual({ page: 'control' });
  });

  it('opens the page that builds links, also for an unknown design', () => {
    expect(parseRoute('/view', '')).toMatchObject({ page: 'chooser', settings: { design: null } });
    expect(parseRoute('/view/', '?lanes=2')).toMatchObject({
      page: 'chooser',
      settings: { design: null, lanes: [1] },
    });
    expect(parseRoute('/view/Non Sense', '')).toMatchObject({ page: 'chooser' });
    expect(resolveRoute(parseRoute('/view/nonsense', ''))).toMatchObject({ page: 'chooser' });
  });

  it('opens a preset by its slug', () => {
    expect(parseRoute('/preset/tv-wohnzimmer', '')).toEqual({
      page: 'preset',
      slug: 'tv-wohnzimmer',
    });
    expect(parseRoute(presetUrl('a b'), '')).toEqual({ page: 'preset', slug: 'a b' });
    expect(parseRoute('/preset', '')).toEqual({ page: 'control' });
    expect(parseRoute('/preset/%E0', '')).toEqual({ page: 'control' });
  });

  it('opens a design with its lanes, colour scheme, theme and language', () => {
    expect(parseRoute('/view/tv', '?lanes=1,3&mode=dark&theme=club&lang=de')).toEqual({
      page: 'view',
      settings: {
        design: 'slotpilot-tv',
        lanes: [0, 2],
        mode: 'dark',
        theme: 'club',
        language: 'de',
        ...quiet,
      },
    });
  });

  it("reads an old link's colour scheme as a theme of that name, which there is not", () => {
    const route = parseRoute('/view/tv', '?theme=dark');
    expect(route.page === 'view' && route.settings.mode).toBeNull();
    expect(route.page === 'view' && route.settings.theme).toBe('dark');
  });

  it('takes a theme of a package by its id, `<package>/<part>`', () => {
    const route = parseRoute('/view/tv', '?theme=club%2Fcolours');
    expect(route.page === 'view' && route.settings.theme).toBe('club/colours');
    for (const theme of ['club/', 'a/b/c', 'Club/x']) {
      const other = parseRoute('/view/tv', `?theme=${encodeURIComponent(theme)}`);
      expect(other.page === 'view' && other.settings.theme, theme).toBeNull();
    }
  });

  it('chooses the standard as a theme by its id', () => {
    const route = parseRoute('/view/tv', '?theme=standard&mode=light');
    expect(route.page === 'view' && route.settings).toMatchObject({
      mode: 'light',
      theme: 'standard',
    });
  });

  it('opens the driver cockpit', () => {
    expect(parseRoute('/view/cockpit', '?lanes=2')).toEqual({
      page: 'view',
      settings: {
        design: 'slotpilot-cockpit',
        lanes: [1],
        mode: null,
        theme: null,
        language: null,
        ...quiet,
      },
    });
  });

  it('opens the driver cockpit in columns, one per lane', () => {
    expect(parseRoute('/view/columns', '?lanes=1,2')).toEqual({
      page: 'view',
      settings: {
        design: 'slotpilot-columns',
        lanes: [0, 1],
        mode: null,
        theme: null,
        language: null,
        ...quiet,
      },
    });
  });

  it('opens the analog view with sports gauges', () => {
    expect(parseRoute('/view/sport', '')).toEqual({
      page: 'view',
      settings: {
        design: 'slotpilot-sport',
        lanes: null,
        mode: null,
        theme: null,
        language: null,
        ...quiet,
      },
    });
  });

  it('opens the analog chronograph and vintage board', () => {
    for (const name of ['chrono', 'vintage'] as const) {
      const design = builtinViewId(name);
      expect(parseRoute(`/view/${design}`, '')).toEqual({
        page: 'view',
        settings: { design, lanes: null, mode: null, theme: null, language: null, ...quiet },
      });
    }
  });

  it('is no place for the analysis: an old analysis link opens the chooser', () => {
    for (const search of ['', '?result=12']) {
      const route = resolveRoute(parseRoute('/view/analysis', search));
      expect(route.page).toBe('chooser');
      expect(route.page === 'chooser' && route.settings.design).toBeNull();
    }
  });

  it('offers the analysis neither in the chooser nor in presets', () => {
    expect(viewIds).not.toContain('analysis');
    expect(resolvePending(viewFromPreset({ design: 'analysis' }), 'first').design).toBe(
      defaultView().id,
    );
  });

  it("reads the sound and announced events; the voice is the service's", () => {
    expect(
      parseRoute('/view/tv', '?sound=on&voice=de_DE-thorsten-medium&say=race_started,finished'),
    ).toEqual({
      page: 'view',
      settings: {
        design: 'slotpilot-tv',
        lanes: null,
        mode: null,
        theme: null,
        language: null,
        sound: true,
        say: ['race_started', 'finished'],
        tones: [...defaultTones],
        speed: 'scale',
        winner: true,
        startLights: true,
        controls: true,
        logo: true,
        ownSounds: true,
        slideshow: true,
        rain: true,
        ghost: 'off' as const,
        options: {},
        pending: false,
      },
    });
  });

  it('reads the signal tones', () => {
    const route = parseRoute('/view/tv', '?sound=on&tones=final_lap,lap_completed');
    expect(route.page === 'view' && route.settings.tones).toEqual(['lap_completed', 'final_lap']);
    const none = parseRoute('/view/tv', '?sound=on&tones=');
    expect(none.page === 'view' && none.settings.tones).toEqual([]);
  });

  it('reads what the ghost drives against, off by default', () => {
    const ghost = (search: string) => {
      const route = parseRoute('/view/cockpit', search);
      return route.page === 'view' && route.settings.ghost;
    };
    expect(ghost('?ghost=run')).toBe('run');
    expect(ghost('?ghost=track')).toBe('track');
    expect(ghost('?ghost=record')).toBe('record');
    expect(ghost('?ghost=off')).toBe('off');
    expect(ghost('?ghost=boo')).toBe('off');
    expect(ghost('')).toBe('off');
  });

  it('reads how speeds are shown, scaled up by default', () => {
    const speed = (search: string) => {
      const route = parseRoute('/view/tv', search);
      return route.page === 'view' && route.settings.speed;
    };
    expect(speed('?speed=off')).toBe('off');
    expect(speed('?speed=real')).toBe('real');
    expect(speed('?speed=warp')).toBe('scale');
    expect(speed('')).toBe('scale');
  });

  it('shows the winner screen unless the link says winner=off', () => {
    const winner = (search: string) => {
      const route = parseRoute('/view/tv', search);
      return route.page === 'view' && route.settings.winner;
    };
    expect(winner('')).toBe(true);
    expect(winner('?winner=off')).toBe(false);
    expect(winner('?winner=on')).toBe(true);
    expect(winner('?winner=nope')).toBe(true);
  });

  it('shows the start lights unless the link says start_lights=off', () => {
    const lights = (search: string) => {
      const route = parseRoute('/view/tv', search);
      return route.page === 'view' && route.settings.startLights;
    };
    expect(lights('')).toBe(true);
    expect(lights('?start_lights=off')).toBe(false);
    expect(lights('?start_lights=on')).toBe(true);
    expect(lights('?start_lights=nope')).toBe(true);
  });

  it('shows the logo unless the link says track_logo=off', () => {
    const logo = (search: string) => {
      const route = parseRoute('/view/tv', search);
      return route.page === 'view' && route.settings.logo;
    };
    expect(logo('')).toBe(true);
    expect(logo('?track_logo=off')).toBe(false);
    expect(logo('?track_logo=on')).toBe(true);
    expect(logo('?track_logo=nope')).toBe(true);
  });

  it("plays the winners' own melodies unless the link says own_sounds=off", () => {
    const own = (search: string) => {
      const route = parseRoute('/view/tv', search);
      return route.page === 'view' && route.settings.ownSounds;
    };
    expect(own('?sound=on')).toBe(true);
    expect(own('?sound=on&own_sounds=off')).toBe(false);
    expect(own('?own_sounds=on')).toBe(true);
    expect(own('?own_sounds=nope')).toBe(true);
  });

  it('shows the slide show while idle unless the link says slideshow=off', () => {
    const shows = (search: string) => {
      const route = parseRoute('/view/tv', search);
      return route.page === 'view' && route.settings.slideshow;
    };
    expect(shows('')).toBe(true);
    expect(shows('?slideshow=off')).toBe(false);
    expect(shows('?slideshow=nope')).toBe(true);
  });

  it('lets rain fall unless the link says rain=off', () => {
    const rains = (search: string) => {
      const route = parseRoute('/view/tv', search);
      return route.page === 'view' && route.settings.rain;
    };
    expect(rains('')).toBe(true);
    expect(rains('?rain=off')).toBe(false);
    expect(rains('?rain=nope')).toBe(true);
  });

  it('keeps the start light tones when the lights are hidden', () => {
    const route = parseRoute('/view/tv', '?sound=on&tones=start_lights&start_lights=off');
    expect(route.page === 'view' && route.settings.tones).toEqual(['start_lights']);
    expect(route.page === 'view' && route.settings.startLights).toBe(false);
  });

  it('takes the start light tones from tones, not from say', () => {
    const route = parseRoute('/view/tv', '?sound=on&say=finished,start_lights&tones=start_lights');
    expect(route.page === 'view' && route.settings.say).toEqual(['finished']);
    expect(route.page === 'view' && route.settings.tones).toEqual(['start_lights']);
  });

  it('leaves out what is not given or not valid', () => {
    expect(parseRoute('/view/tower', '?mode=pink&theme=Not%20an%20id&lang=xx')).toEqual({
      page: 'view',
      settings: {
        design: 'slotpilot-tower',
        lanes: null,
        mode: null,
        theme: null,
        language: null,
        ...quiet,
      },
    });
  });

  it('opens the chooser for an empty or unknown design, keeping the rest', () => {
    expect(parseRoute('/view', '')).toEqual({
      page: 'chooser',
      settings: { design: null, lanes: null, mode: null, theme: null, language: null, ...quiet },
    });
    expect(resolveRoute(parseRoute('/view/gauges', '?lanes=2&lang=en'))).toEqual({
      page: 'chooser',
      settings: { design: null, lanes: [1], mode: null, theme: null, language: 'en', ...quiet },
    });
  });

  it('gives the chooser in the app the same draft as the route', () => {
    for (const search of ['', '?lanes=2&lang=en&sound=on&say=penalty', '?winner=off&rain=off']) {
      const route = parseRoute('/view', search);
      expect(route.page === 'chooser' && route.settings).toEqual(chooserDraft(search));
    }
  });
});

describe('toggleLane', () => {
  it('takes a lane out of all lanes', () => {
    expect(toggleLane(null, 1, 4)).toEqual([0, 2, 3]);
  });

  it('adds a lane, in lane order', () => {
    expect(toggleLane([3], 0, 4)).toEqual([0, 3]);
  });

  it('means all lanes again once every lane of the track is chosen', () => {
    expect(toggleLane([0, 2, 3], 1, 4)).toBeNull();
  });

  it('may end with no lane', () => {
    expect(toggleLane([2], 2, 4)).toEqual([]);
  });
});

describe('viewPath', () => {
  it('is the path of each view by its id, below the chooser', () => {
    expect(viewPath('slotpilot-tv')).toBe('/view/slotpilot-tv');
    for (const entry of viewEntries()) {
      expect(viewPath(entry.id)).toBe(`/view/${entry.id}`);
      expect(parseRoute(viewPath(entry.id), '')).toMatchObject({
        page: 'view',
        settings: { design: entry.id },
      });
    }
  });

  it('is where the link of a view starts', () => {
    for (const entry of viewEntries()) {
      const settings = { ...viewFromPreset({}), design: entry.id as ViewSettings['design'] };
      expect(viewUrl(settings)).toBe(viewPath(entry.id));
      expect(viewUrl({ ...settings, mode: 'dark' })).toBe(`${viewPath(entry.id)}?mode=dark`);
    }
  });
});

describe('viewUrl', () => {
  it('builds the link of a view', () => {
    expect(
      viewUrl({
        design: 'slotpilot-tv',
        lanes: [0, 2],
        mode: 'dark',
        theme: 'club',
        language: 'de',
        ...quiet,
      }),
    ).toBe('/view/slotpilot-tv?lanes=1,3&mode=dark&theme=club&lang=de');
  });

  it('keeps the colour scheme and theme when the arrow keys step to the next design', () => {
    const route = parseRoute('/view/tv', '?mode=light&theme=slotpilot-neon');
    if (route.page !== 'view') throw new Error('no view');
    const next = viewUrl({ ...route.settings, design: stepDesign(route.settings.design, 1) });
    expect(next).toBe('/view/slotpilot-tower?mode=light&theme=slotpilot-neon');
  });

  it('leaves out lanes, colour scheme, theme and language that follow the defaults', () => {
    expect(
      viewUrl({
        design: 'slotpilot-tower',
        lanes: null,
        mode: null,
        theme: null,
        language: null,
        ...quiet,
      }),
    ).toBe('/view/slotpilot-tower');
  });

  it('reads back what it builds', () => {
    const settings: ViewSettings = {
      design: 'slotpilot-tower',
      lanes: [1, 4, 7],
      mode: 'light',
      theme: 'slotpilot-scanner',
      language: 'en',
      sound: true,
      say: ['lap_completed', 'final_lap'],
      tones: ['lap_completed', 'fuel_low'],
      speed: 'real',
      winner: false,
      startLights: false,
      controls: false,
      logo: false,
      ownSounds: false,
      slideshow: false,
      rain: false,
      ghost: 'record',
      options: {},
      pending: false,
    };
    const url = new URL(viewUrl(settings), 'http://track');
    expect(parseRoute(url.pathname, url.search)).toEqual({ page: 'view', settings });
  });

  it('opens a view as a preview with preview=1, which its own link never holds', () => {
    const route = parseRoute('/view/tv', '?preview=1&replay=0&replay_at=500&mode=dark');
    expect(route).toMatchObject({ page: 'view', preview: true, replay: 0 });
    expect(parseRoute('/view/tv', '?preview=0')).not.toHaveProperty('preview');
    expect(parseRoute('/view/tv', '?preview=yes')).not.toHaveProperty('preview');
    if (route.page !== 'view') throw new Error('no view');
    expect(viewUrl(route.settings, 0)).toBe('/view/slotpilot-tv?replay=0&mode=dark');
  });

  it('opens the draft of the layout editor only as a preview', () => {
    expect(parseRoute(`/view/${LAYOUT_DRAFT_VIEW}`, '?preview=1&mode=dark')).toMatchObject({
      page: 'view',
      preview: true,
      settings: { design: LAYOUT_DRAFT_VIEW, pending: false, mode: 'dark' },
    });
    expect(parseRoute(`/view/${LAYOUT_DRAFT_VIEW}`, '')).toMatchObject({ page: 'chooser' });
    expect(parseRoute(`/view/${LAYOUT_DRAFT_VIEW}`, '?preview=0')).toMatchObject({
      page: 'chooser',
    });
  });

  it('opens the sample page of the interface in the colour scheme of its link', () => {
    expect(parseRoute('/design-sample', '?mode=dark')).toEqual({
      page: 'design-sample',
      mode: 'dark',
    });
    expect(parseRoute('/design-sample/', '?mode=blue')).toEqual({
      page: 'design-sample',
      mode: null,
    });
    expect(parseRoute('/design-sample/x', '')).toEqual({ page: 'control' });
  });

  it('replays a saved result on the display alone', () => {
    const route = parseRoute('/view/tv', '?replay=42&lanes=2');
    expect(route).toMatchObject({ page: 'view', replay: 42, settings: { lanes: [1] } });
    expect(parseRoute('/view/tv', '?replay=x')).not.toHaveProperty('replay');
    if (route.page !== 'view') throw new Error('no view');
    const url = viewUrl(route.settings, 42);
    expect(url).toBe('/view/slotpilot-tv?replay=42&lanes=2');
    expect(parseRoute('/view/tv', url.split('?')[1])).toEqual(route);
    // Where its replay stands, for a reload; not that of another result.
    const position = { result: 42, scope: 'own' as const, at_ms: 9_000, speed: 2, paused: true };
    const kept = viewUrl(route.settings, 42, position);
    expect(kept).toBe(
      '/view/slotpilot-tv?replay=42&replay_at=9000&replay_speed=2&replay_paused=on&lanes=2',
    );
    expect(parseRoute('/view/tv', kept.split('?')[1])).toEqual(route);
    expect(viewUrl(route.settings, 42, { ...position, result: 7 })).toBe(url);
    expect(replayViewUrl('slotpilot-cockpit', 7)).toBe('/view/slotpilot-cockpit?replay=7');
  });

  it('replays a saved result in each view with lanes, at its path', () => {
    for (const entry of replayEntries()) {
      const url = replayViewUrl(entry.id, 7);
      expect(url).toBe(`${viewPath(entry.id)}?replay=7`);
      const [path, query] = url.split('?');
      expect(parseRoute(path, `?${query}`)).toMatchObject({
        page: 'view',
        replay: 7,
        settings: { design: entry.id },
      });
    }
  });

  it('writes sound settings only when they differ from the defaults', () => {
    const base = {
      design: 'slotpilot-tv' as const,
      lanes: null,
      mode: null,
      theme: null,
      language: null,
    };
    const sound = {
      ...base,
      sound: true,
      say: [...defaultSay],
      tones: [...defaultTones],
      speed: 'scale' as const,
      winner: true,
      startLights: true,
      controls: true,
      logo: true,
      ownSounds: true,
      slideshow: true,
      rain: true,
      ghost: 'off' as const,
      options: {},
      pending: false,
    };
    expect(viewUrl(sound)).toBe('/view/slotpilot-tv?sound=on');
    expect(viewUrl({ ...sound, say: [] })).toBe('/view/slotpilot-tv?sound=on&say=');
    expect(viewUrl({ ...sound, tones: [] })).toBe('/view/slotpilot-tv?sound=on&tones=');
    expect(viewUrl({ ...sound, tones: ['final_lap'] })).toBe(
      '/view/slotpilot-tv?sound=on&tones=final_lap',
    );
    expect(viewUrl({ ...sound, speed: 'off' })).toBe('/view/slotpilot-tv?sound=on&speed=off');
    expect(viewUrl({ ...sound, winner: false })).toBe('/view/slotpilot-tv?sound=on&winner=off');
    expect(viewUrl({ ...sound, startLights: false })).toBe(
      '/view/slotpilot-tv?sound=on&start_lights=off',
    );
    expect(viewUrl({ ...sound, logo: false })).toBe('/view/slotpilot-tv?sound=on&track_logo=off');
    expect(viewUrl({ ...sound, ownSounds: false })).toBe(
      '/view/slotpilot-tv?sound=on&own_sounds=off',
    );
    expect(viewUrl({ ...sound, slideshow: false })).toBe(
      '/view/slotpilot-tv?sound=on&slideshow=off',
    );
    expect(viewUrl({ ...sound, rain: false })).toBe('/view/slotpilot-tv?sound=on&rain=off');
    expect(viewUrl({ ...sound, ghost: 'track' })).toBe('/view/slotpilot-tv?sound=on&ghost=track');
  });
});

describe('presets', () => {
  const settings: ViewSettings = {
    design: 'slotpilot-tower',
    lanes: [0, 3],
    mode: 'dark',
    theme: 'slotpilot-neon',
    language: 'de',
    sound: true,
    say: ['race_started', 'lap_completed'],
    tones: ['lap_completed', 'final_lap'],
    speed: 'off',
    winner: false,
    startLights: false,
    controls: false,
    logo: false,
    ownSounds: false,
    slideshow: false,
    rain: false,
    ghost: 'run',
    options: {},
    pending: false,
  };

  it('links to a preset by its slug', () => {
    expect(presetUrl('tv')).toBe('/preset/tv');
    expect(presetUrl('a b')).toBe('/preset/a%20b');
  });

  it('stores the view settings and reads them back', () => {
    const stored = JSON.parse(JSON.stringify(presetSettings(settings)));
    expect(viewFromPreset(stored)).toEqual(settings);
  });

  it('gives missing or broken values their defaults and ignores unknown fields', () => {
    expect(viewFromPreset({})).toEqual({
      design: 'slotpilot-tv',
      lanes: null,
      mode: null,
      theme: null,
      language: null,
      ...quiet,
    });
    expect(
      viewFromPreset({
        design: 'Gauges!',
        lanes: [3, 'x', 16, -1, 3, 1.5, 0],
        mode: 'pink',
        theme: 'Pink!',
        language: 'xx',
        sound: 'yes',
        voice: 7,
        say: ['finished', 'bogus'],
        tones: ['race_resumed', 'fuel_low', 'bogus'],
        speed: 'fast',
        winner: 'no',
        start_lights: 'no',
        track_logo: 'no',
        own_sounds: 'no',
        slideshow: 'no',
        rain: 'no',
        ghost: 'ghost',
        later: { anything: true },
      }),
    ).toEqual({
      design: 'slotpilot-tv',
      lanes: [0, 3],
      mode: null,
      theme: null,
      language: null,
      sound: false,
      say: ['finished'],
      tones: ['fuel_low'],
      speed: 'scale',
      winner: true,
      startLights: true,
      controls: true,
      logo: true,
      ownSounds: true,
      slideshow: true,
      rain: true,
      ghost: 'off' as const,
      options: {},
      pending: false,
    });
    expect(viewFromPreset(null).design).toBe('slotpilot-tv');
  });

  it('reads the colour scheme of a preset saved before themes from its theme', () => {
    for (const mode of ['light', 'dark'] as const) {
      const old = viewFromPreset({ design: 'tv', theme: mode });
      expect(old.mode).toBe(mode);
      expect(old.theme).toBeNull();
      // Saved again, it has the new form.
      expect(presetSettings(old)).toMatchObject({ mode, theme: null });
    }
    expect(viewFromPreset({ design: 'tv' })).toMatchObject({ mode: null, theme: null });
  });

  it('keeps the colour scheme and theme of a preset that has both', () => {
    expect(viewFromPreset({ design: 'tv', mode: 'light', theme: 'club' })).toMatchObject({
      mode: 'light',
      theme: 'club',
    });
    expect(viewFromPreset({ design: 'tv', mode: 'dark', theme: 'standard' })).toMatchObject({
      mode: 'dark',
      theme: 'standard',
    });
    expect(viewFromPreset({ design: 'tv', mode: null, theme: 'club' })).toMatchObject({
      mode: null,
      theme: 'club',
    });
  });

  it('shows the start lights of a preset saved before the option, hides them when it says so', () => {
    expect(viewFromPreset({ design: 'tv', winner: true }).startLights).toBe(true);
    expect(viewFromPreset({ design: 'tv', start_lights: false }).startLights).toBe(false);
    expect(presetSettings({ ...settings, startLights: true }).start_lights).toBe(true);
  });

  it("shows race control's buttons unless the link or preset says no", () => {
    const controls = (search: string) => {
      const route = parseRoute('/view/slotpilot-tv', search);
      return route.page === 'view' && route.settings.controls;
    };
    expect(controls('')).toBe(true);
    expect(controls('?controls=on')).toBe(true);
    expect(controls('?controls=off')).toBe(false);
    expect(viewUrl({ ...viewFromPreset({ design: 'tv' }), controls: false })).toBe(
      '/view/slotpilot-tv?controls=off',
    );
    expect(viewUrl(viewFromPreset({ design: 'tv' }))).toBe('/view/slotpilot-tv');
    expect(viewFromPreset({ design: 'tv', winner: true }).controls).toBe(true);
    expect(viewFromPreset({ design: 'tv', controls: false }).controls).toBe(false);
    expect(presetSettings({ ...settings, controls: true }).controls).toBe(true);
  });

  it('shows the logo of a preset saved before the option, hides it when it says so', () => {
    expect(viewFromPreset({ design: 'tv', winner: true }).logo).toBe(true);
    expect(viewFromPreset({ design: 'tv', track_logo: false }).logo).toBe(false);
    expect(presetSettings({ ...settings, logo: true }).track_logo).toBe(true);
  });

  it('plays own melodies with a preset saved before the option, not when it says so', () => {
    expect(viewFromPreset({ design: 'tv', sound: true }).ownSounds).toBe(true);
    expect(viewFromPreset({ design: 'tv', own_sounds: false }).ownSounds).toBe(false);
    expect(presetSettings({ ...settings, ownSounds: true }).own_sounds).toBe(true);
  });

  it('shows the slide show with a preset saved before the option, not when it says so', () => {
    expect(viewFromPreset({ design: 'tv', winner: true }).slideshow).toBe(true);
    expect(viewFromPreset({ design: 'tv', slideshow: false }).slideshow).toBe(false);
    expect(presetSettings({ ...settings, slideshow: true }).slideshow).toBe(true);
  });

  it('lets rain fall with a preset saved before the option, not when it says so', () => {
    expect(viewFromPreset({ design: 'tv', winner: true }).rain).toBe(true);
    expect(viewFromPreset({ design: 'tv', rain: false }).rain).toBe(false);
    expect(viewFromPreset({ design: 'phone' }).ghost).toBe('off');
    expect(viewFromPreset({ design: 'phone', ghost: 'record' }).ghost).toBe('record');
    expect(presetSettings({ ...settings, rain: true }).rain).toBe(true);
  });
});

describe('views without own settings', () => {
  /** Every setting changed, and own settings none of these views has. */
  const changed = (design: ViewSettings['design']): ViewSettings => ({
    design,
    lanes: [0, 2],
    mode: 'dark',
    theme: 'slotpilot-neon',
    language: 'de',
    sound: true,
    say: ['race_started'],
    tones: ['final_lap'],
    speed: 'off',
    winner: false,
    startLights: false,
    controls: false,
    logo: false,
    ownSounds: false,
    slideshow: false,
    rain: false,
    ghost: 'run',
    options: { title: 'Final', laps: '3' },
    pending: false,
  });

  it('have the links they had before, by their ids', () => {
    for (const name of builtinViewNames) {
      expect(viewUrl(changed(builtinViewId(name)))).toBe(
        `/view/slotpilot-${name}?lanes=1,3&mode=dark&theme=slotpilot-neon&lang=de&sound=on&` +
          'say=race_started&tones=final_lap&speed=off&winner=off&start_lights=off&controls=off&' +
          'track_logo=off&own_sounds=off&slideshow=off&rain=off&ghost=run',
      );
      expect(
        viewUrl({ ...changed(builtinViewId(name)), lanes: null, sound: false, options: {} }),
      ).toBe(
        `/view/slotpilot-${name}?mode=dark&theme=slotpilot-neon&lang=de&` +
          'say=race_started&tones=final_lap&speed=off&winner=off&start_lights=off&controls=off&' +
          'track_logo=off&own_sounds=off&slideshow=off&rain=off&ghost=run',
      );
    }
  });

  it('are stored in presets as before, by their ids, without options', () => {
    for (const name of builtinViewNames) {
      expect(presetSettings(changed(builtinViewId(name)))).toStrictEqual({
        design: `slotpilot-${name}`,
        lanes: [0, 2],
        mode: 'dark',
        theme: 'slotpilot-neon',
        language: 'de',
        sound: true,
        say: ['race_started'],
        tones: ['final_lap'],
        speed: 'off',
        winner: false,
        start_lights: false,
        controls: false,
        track_logo: false,
        own_sounds: false,
        slideshow: false,
        rain: false,
        ghost: 'run',
      });
    }
  });
});

describe('showsLogo', () => {
  it('holds without a winner screen for the designs that show the logo themselves', () => {
    expect(viewIds.filter((id) => showsLogo(id, false))).toEqual([
      'slotpilot-tv',
      'slotpilot-tower',
      'slotpilot-phone',
      'slotpilot-sport',
      'slotpilot-chrono',
      'slotpilot-vintage',
      'slotpilot-boards',
      'slotpilot-bracket',
    ]);
  });

  it('holds with a winner screen for every design it covers, so all but the chaos button', () => {
    expect(viewIds.filter((id) => !showsLogo(id, true))).toEqual(['slotpilot-chaos']);
  });
});

describe('the older names of the views', () => {
  /** A link with every parameter a view's link may hold, and one unknown. */
  const query =
    '?replay=3&replay_at=9000&replay_speed=2&replay_paused=on&preview=1&lanes=1,3&mode=dark&' +
    'theme=slotpilot-neon&lang=de&sound=on&say=race_started&tones=final_lap&speed=off&' +
    'winner=off&start_lights=off&track_logo=off&own_sounds=off&slideshow=off&rain=off&' +
    'ghost=run&later=1';

  it('open every old link as before, with the view by its id', () => {
    for (const name of aliasedViewNames) {
      const id = builtinViewId(name);
      for (const search of ['', query, '?theme=dark', '?mode=light&theme=club', '?preview=1']) {
        const old = parseRoute(`/view/${name}`, search);
        expect(old).toEqual(parseRoute(`/view/${id}`, search));
        expect(old).toMatchObject({ page: 'view', settings: { design: id } });
      }
      expect(parseRoute(`/view/${name}/`, query)).toEqual(parseRoute(`/view/${id}`, query));
    }
    expect(parseRoute('/view/tv', query)).toMatchObject({
      page: 'view',
      replay: 3,
      preview: true,
      settings: { design: 'slotpilot-tv', lanes: [0, 2], mode: 'dark', theme: 'slotpilot-neon' },
    });
  });

  it('open the chooser for unknown names, as before', () => {
    for (const path of ['/view/%74v', '/view/TV', '/view/slotpilot-', '/view/slotpilot-neon']) {
      expect(parseRoute(path, '?lanes=2')).toMatchObject({
        page: 'chooser',
        settings: { design: null, lanes: [1] },
      });
    }
    // Two parts name a view of a package; SlotPilot's ids are no package's.
    expect(parseRoute('/view/slotpilot-tv/more', '').page).toBe('chooser');
    expect(parseRoute('/view/tv/more', '').page).toBe('chooser');
    expect(parseRoute('/view/slotpilot-tv/more/x', '')).toEqual({ page: 'control' });
  });

  it('rewrite the address of an old link to the id, keeping its query as it is', () => {
    expect(canonicalViewAddress('/view/tv', '?lanes=1,3&mode=dark')).toBe(
      '/view/slotpilot-tv?lanes=1,3&mode=dark',
    );
    expect(canonicalViewAddress('/view/tv/', '')).toBe('/view/slotpilot-tv');
    expect(canonicalViewAddress('/view/tv/', '?lanes=2')).toBe('/view/slotpilot-tv?lanes=2');
    expect(canonicalViewAddress('/view/slotpilot-tv/', '?a=1')).toBe('/view/slotpilot-tv?a=1');
    // Unknown parameters and where a replay stands are kept letter by letter.
    const kept = '?replay=4&replay_at=9000&replay_paused=on&later=%C3%BC&&x';
    expect(canonicalViewAddress('/view/cockpit', kept)).toBe(`/view/slotpilot-cockpit${kept}`);
    for (const name of aliasedViewNames) {
      expect(canonicalViewAddress(`/view/${name}`, '?mode=dark')).toBe(
        `${viewPath(builtinViewId(name))}?mode=dark`,
      );
    }
  });

  it('leave every other address as it is', () => {
    for (const name of builtinViewNames) {
      expect(canonicalViewAddress(`/view/${builtinViewId(name)}`, '?mode=dark')).toBeNull();
    }
    for (const path of [
      '/view',
      '/view/',
      '/view/nonsense',
      '/view/%74v',
      '/view/tv/more',
      '/view/club/tv/more',
      '/preset/tv',
      '/signup',
      '/',
      '/results',
    ]) {
      expect(canonicalViewAddress(path, '?lanes=2')).toBeNull();
    }
  });

  it('leave the address of a view of a package as it is, by its two parts', () => {
    for (const path of ['/view/club/tv', '/view/lap-board/board.split']) {
      expect(canonicalViewAddress(path, '?lanes=2')).toBeNull();
      expect(parseRoute(path, '?lanes=2')).toMatchObject({
        page: 'view',
        settings: { design: path.slice('/view/'.length), pending: true },
      });
    }
  });

  it('read old presets with the view by its id, which their next save writes', () => {
    // The preset "TV" of an installation of the first release, as stored
    // there (crates/slotpilot-store/tests/data/a9736f8).
    const fixture = viewFromPreset(JSON.parse('{"design":"tower","lanes":[1,2]}'));
    expect(fixture).toMatchObject({ design: 'slotpilot-tower', lanes: [1, 2] });
    expect(presetSettings(fixture)).toMatchObject({ design: 'slotpilot-tower', lanes: [1, 2] });
    // A preset saved before with every setting: saved again, only its view
    // changes, to the id.
    const tv = {
      design: 'tv',
      lanes: null,
      mode: 'dark',
      theme: null,
      language: null,
      sound: false,
      say: ['race_started', 'lap_completed', 'finished'],
      tones: ['start_lights', 'final_lap', 'fuel_low'],
      speed: 'scale',
      winner: true,
      start_lights: true,
      track_logo: true,
      own_sounds: true,
      slideshow: true,
      rain: true,
      ghost: 'off',
    };
    const read = viewFromPreset(tv);
    expect(read.design).toBe('slotpilot-tv');
    expect(presetSettings(read)).toStrictEqual({ ...tv, controls: true, design: 'slotpilot-tv' });
    expect(viewFromPreset({ design: 'tv' }).design).toBe('slotpilot-tv');
    const phone = viewFromPreset({ design: 'phone', theme: 'dark' });
    expect(phone).toMatchObject({ design: 'slotpilot-phone', mode: 'dark', theme: null });
    expect(presetSettings(phone)).toMatchObject({ design: 'slotpilot-phone', mode: 'dark' });
    expect(presetSettings(phone)).not.toHaveProperty('options');
    for (const name of aliasedViewNames) {
      expect(viewFromPreset({ design: name }).design).toBe(builtinViewId(name));
      expect(viewFromPreset({ design: builtinViewId(name) }).design).toBe(builtinViewId(name));
    }
  });

  it('give a preset of an unknown view the first view', () => {
    for (const design of ['%74v', 'TV', 'slotpilot-neon', 7]) {
      expect(viewFromPreset({ design })).toMatchObject({ design: 'slotpilot-tv', pending: false });
    }
    expect(resolvePending(viewFromPreset({ design: 'gauges' }), 'first').design).toBe(
      'slotpilot-tv',
    );
  });

  it('are never written: links, replays and presets read back as they were', () => {
    const aliases = viewEntries().flatMap((entry) => entry.aliases);
    for (const entry of viewEntries()) {
      const settings: ViewSettings = {
        ...viewFromPreset({}),
        design: entry.id as ViewSettings['design'],
        lanes: [1],
        mode: 'light',
      };
      const url = new URL(viewUrl(settings, 5), 'http://track');
      expect(parseRoute(url.pathname, url.search)).toEqual({ page: 'view', settings, replay: 5 });
      expect(viewFromPreset(JSON.parse(JSON.stringify(presetSettings(settings))))).toEqual(
        settings,
      );
      const paths = [
        viewPath(entry.id),
        url.pathname,
        new URL(replayViewUrl(entry.id, 5), 'http://track').pathname,
      ];
      for (const path of paths) {
        expect(path).toBe(`/view/${entry.id}`);
        for (const alias of aliases) expect(path).not.toBe(`/view/${alias}`);
      }
      expect(aliases).not.toContain(presetSettings(settings).design);
    }
  });
});

describe('views of packages, named before the page has them', () => {
  /** Puts the layouts `ids` into the directory, as the views of packages. */
  const loaded = (...ids: string[]) =>
    registerPackageEntries({
      layouts: ids.map(
        (id) =>
          ({
            id,
            name: id,
            version: '1.0.0',
            enabled: true,
            layout: starterLayout(),
            files: {},
          }) as LayoutDetail,
      ),
    });
  afterEach(() => loaded());

  const query = '?lanes=2&mode=dark&o.size=big&o.shown=on&o.empty=';
  const raw = { size: 'big', shown: 'on', empty: '' };

  it('keeps the id and the own settings of a link as they came, pending', () => {
    expect(parseRoute('/view/club/tv', query)).toEqual({
      page: 'view',
      settings: {
        design: 'club/tv',
        lanes: [1],
        mode: 'dark',
        theme: null,
        language: null,
        ...quiet,
        options: raw,
        pending: true,
      },
    });
    expect(parseRoute('/view/9/board', '?replay=4&preview=1')).toMatchObject({
      page: 'view',
      replay: 4,
      preview: true,
      settings: { design: '9/board', pending: true },
    });
    // A plugin's view with a name of its own.
    expect(parseRoute('/view/lap-board/board.split', query)).toMatchObject({
      page: 'view',
      settings: { design: 'lap-board/board.split', options: raw, pending: true },
    });
  });

  it('opens the chooser at once for a name no package can have', () => {
    const names = [
      'Club',
      'club',
      'slotpilot-neon',
      'new',
      '-x',
      'board.',
      'club/tv.',
      'club/Tv',
      'slotpilot-x/y',
      'new/tv',
      'club/-tv',
      'a/b.c.d',
      'a/b.C',
      'club.tv',
    ];
    for (const path of names.map((name) => `/view/${name}`)) {
      expect(parseRoute(path, '').page).toBe('chooser');
    }
  });

  it('writes a pending link and preset back as they came, and reads them again', () => {
    const route = parseRoute('/view/club/tv', query);
    const settings = route.page === 'view' ? route.settings : null;
    const url = new URL(viewUrl(settings!), 'http://track');
    expect(url.pathname).toBe('/view/club/tv');
    expect(parseRoute(url.pathname, url.search)).toEqual(route);
    const stored = JSON.parse(JSON.stringify(presetSettings(settings!)));
    expect(stored).toMatchObject({ design: 'club/tv', options: raw });
    expect(viewFromPreset(stored)).toEqual(settings);
  });

  it('opens the layout once the page has it, with the own settings of the link', () => {
    const route = parseRoute('/view/club/tv', query);
    loaded('club/tv');
    expect(resolveRoute(route)).toEqual({
      page: 'view',
      settings: { ...(route.page === 'view' ? route.settings : {}), pending: false },
    });
    // Known from the start, it is not pending at all.
    expect(parseRoute('/view/club/tv', query)).toMatchObject({
      settings: { design: 'club/tv', pending: false },
    });
  });

  it('opens the chooser with the rest of the link for a layout no package has', () => {
    const route = parseRoute('/view/club/tv', '?lanes=2&lang=en');
    loaded('club/board');
    expect(resolveRoute(route)).toEqual(parseRoute('/view', '?lanes=2&lang=en'));
    expect(
      resolvePending(route.page === 'view' ? route.settings : viewFromPreset({}), 'chooser'),
    ).toBeNull();
  });

  it('shows the layout of a preset once the page has it, else the first view', () => {
    const pending = viewFromPreset({ design: 'club/tv', mode: 'dark', options: { size: 'big' } });
    expect(pending).toMatchObject({ design: 'club/tv', pending: true, options: { size: 'big' } });
    loaded('club/tv');
    expect(resolvePending(pending, 'first')).toEqual({ ...pending, pending: false });
    loaded();
    expect(resolvePending(pending, 'first')).toEqual({
      ...pending,
      design: 'slotpilot-tv',
      pending: false,
    });
  });

  it('shows the first view for a preset of a view of a plugin no package has any more', () => {
    // As after its package was deleted: the views of packages come without it.
    loaded();
    for (const design of ['lap-board/board', 'lap-board/board.split']) {
      const pending = viewFromPreset({ design, options: { size: 'big' } });
      expect(pending).toMatchObject({ design, pending: true });
      expect(resolvePending(pending, 'first')).toEqual({
        ...pending,
        design: 'slotpilot-tv',
        pending: false,
      });
    }
  });

  it('takes a layout switched off as one no package has', () => {
    const route = parseRoute('/view/club/tv', '');
    loaded('club/tv');
    // Switched off, the views of packages come without it.
    loaded();
    expect(resolveRoute(route).page).toBe('chooser');
  });

  it('leaves settings and routes that are not pending as they are', () => {
    const route = parseRoute('/view/slotpilot-tv', '?lanes=2');
    expect(resolveRoute(route)).toBe(route);
    const settings = viewFromPreset({ design: 'tower' });
    expect(resolvePending(settings, 'first')).toBe(settings);
    const chooser = parseRoute('/view', '');
    expect(resolveRoute(chooser)).toBe(chooser);
  });
});
