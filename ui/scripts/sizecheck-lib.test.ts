/// <reference types="node" />
import { describe, expect, it } from 'vitest';
import { builtinViewId, builtinViewNames } from '../src/lib/views/viewIds.ts';
import {
  crowds,
  fillPath,
  mergeFindings,
  pageSpecs,
  parseTiers,
  reach,
  reportText,
  seedNames,
  seenAt,
  severityOf,
  shotsOf,
  sizeName,
  sizes,
  tells,
  tucked,
  tierNames,
  worst,
  type Clip,
  type Measured,
  type RawFinding,
  type Seed,
  type Shot,
} from './sizecheck-lib.ts';

/** What the app itself says of its pages and addresses. Loaded by names
 * TypeScript does not follow: these modules are checked with the app, whose
 * imports have no endings, not with the scripts. */
const [menuModule, routeModule] = ['../src/lib/menu', '../src/lib/views/route'];
const { pages, pageUrl, placeFromPath } = (await import(menuModule)) as {
  pages: readonly string[];
  pageUrl(page: string, editor?: unknown, tab?: unknown): string;
  placeFromPath(path: string): { page: string; editor: unknown; tab?: unknown };
};
const { parseRoute } = (await import(routeModule)) as {
  parseRoute(path: string, search: string): { page: string };
};

const seed = Object.fromEntries(seedNames.map((name) => [name, `${name}-1`])) as Seed;

/** What a page's name in the list stands for besides the menu's pages. */
const otherPages = ['layout_editor', 'first_administrator'];

describe('the pages of the size check', () => {
  it('has every page of the menu and every race view built in, and no other', () => {
    const listed = new Set(pageSpecs.map((spec) => spec.page));
    const views = builtinViewNames.map((view) => `view-${view}`);
    expect([...listed].sort()).toEqual([...pages, ...views, ...otherPages].sort());
  });

  it('has each page once in a tier, with states of different names', () => {
    const names = pageSpecs.map((spec) => `${spec.tier} ${spec.page}`);
    expect(new Set(names).size).toBe(names.length);
    for (const spec of pageSpecs) {
      const states = spec.states.map((state) => state.name);
      expect(new Set(states).size, spec.page).toBe(states.length);
      expect(states.length, spec.page).toBeGreaterThan(0);
    }
  });

  it('opens each page and form by an address the app knows', () => {
    for (const spec of pageSpecs) {
      for (const state of spec.states) {
        const url = new URL(fillPath(state.path, seed), 'http://localhost');
        const what = `${spec.page} ${state.name}`;
        const route = parseRoute(url.pathname, url.search);
        if (spec.view !== undefined) {
          expect(url.pathname, what).toBe(`/view/${builtinViewId(spec.view)}`);
          expect(route.page, what).toBe('view');
        } else if (spec.page === 'first_administrator') {
          // At every address, as long as there is none.
          expect(url.pathname, what).toBe('/');
          expect(state.during, what).toBe('unclaimed');
        } else if (url.pathname === '/signup') {
          expect(route.page, what).toBe('signup');
        } else {
          const place = placeFromPath(url.pathname);
          const page = spec.page === 'layout_editor' ? 'extensions' : spec.page;
          expect(place.page, what).toBe(page);
          // A path not known would open the table instead of the form.
          const own = pageUrl(page, place.editor, place.tab);
          expect([own, pageUrl(page)], what).toContain(url.pathname);
        }
      }
    }
  });

  it('fails for an address with something not seeded', () => {
    expect(() => fillPath('/results/{gone}/view', seed)).toThrow('gone');
  });
});

describe('the shots', () => {
  const at = (tier: 'A' | 'B' | 'C' | 'D', page: string, state: string) =>
    shotsOf([tier]).filter((shot) => shot.page === page && shot.state.name === state);

  it('take a page at every size its tier asks for', () => {
    const all = sizes.map(sizeName);
    const large = sizes.filter((size) => size.class === 'large').map(sizeName);
    expect(at('A', 'results', 'list').map((shot) => sizeName(shot.size))).toEqual(all);
    expect(at('D', 'view-tv', 'running').map((shot) => sizeName(shot.size))).toEqual(large);
    expect(at('D', 'view-tower', 'running').map((shot) => sizeName(shot.size))).toEqual([
      ...large,
      '1080x1920',
    ]);
  });

  it('ask less where a page only has to be usable', () => {
    const demands = (shots: Shot[], what: string) => [
      ...new Set(shots.filter((shot) => shot.size.class === what).map((shot) => shot.demand)),
    ];
    const phone = at('B', 'view-phone', 'choose-lanes');
    expect(demands(phone, 'smartphone')).toEqual(['full']);
    expect(demands(phone, 'large')).toEqual(['usable']);
    const users = at('C', 'users', 'page');
    expect(demands(users, 'smartphone')).toEqual(['usable']);
    expect(demands(users, 'large')).toEqual(['full']);
  });

  it('have a file each, which sorts by tier, page, state and size', () => {
    const files = shotsOf(tierNames).map((shot) => shot.file);
    expect(new Set(files).size).toBe(files.length);
    expect(at('B', 'view-chaos', 'to-arm')[0].file).toBe('B_view-chaos_01-to-arm_0360x0800');
  });

  it('take the tiers named, in their order', () => {
    expect(parseTiers('b, A')).toEqual(['B', 'A']);
    expect(parseTiers(undefined)).toEqual(['A', 'B', 'C', 'D']);
    expect(parseTiers('E')).toBeNull();
    expect(parseTiers('')).toBeNull();
    expect(shotsOf(['B', 'A'])[0].tier).toBe('B');
  });
});

describe('what can be reached', () => {
  const page = { width: 400, height: 800, x: 'scroll', y: 'scroll' } as const;
  const box = { left: 10, top: 10, right: 210, bottom: 30 };
  const clip = (right: number, x: Clip['x']): Clip => ({
    left: 0,
    top: 0,
    right,
    bottom: 100,
    x,
    y: 'hidden',
  });

  it('is all of a box within what is around it', () => {
    expect(reach(box, [clip(300, 'hidden')], page)).toEqual({ cutX: 0, cutY: 0, outX: 0, outY: 0 });
  });

  it('is cut off by what hides it, not by what scrolls', () => {
    expect(reach(box, [clip(150, 'hidden')], page).cutX).toBe(60);
    expect(reach(box, [clip(150, 'scroll')], page).cutX).toBe(0);
    expect(reach(box, [clip(150, 'visible')], page).cutX).toBe(0);
    // Scrolled into view within a list, it is not cut off by what holds
    // the list.
    expect(reach(box, [clip(150, 'scroll'), clip(160, 'hidden')], page).cutX).toBe(0);
  });

  it('is what the page scrolls to, but never what is left of it', () => {
    const wide = { ...box, right: 500 };
    expect(reach(wide, [], page).outX).toBe(0);
    expect(reach(wide, [], { ...page, x: 'hidden' }).outX).toBe(100);
    expect(reach({ ...box, left: -20 }, [], page).outX).toBe(20);
    const low = { ...box, bottom: 900 };
    expect(reach(low, [], page).outY).toBe(0);
    expect(reach(low, [], { ...page, y: 'hidden' }).outY).toBe(100);
  });
});

describe('what a covered text tells', () => {
  it('is a value, a name or a label', () => {
    for (const text of ['1.733', '+1 Runde', ' Elif ', '52 %', 'Übung', 'Яна']) {
      expect(tells(text), text).toBe(true);
    }
  });

  it('is nothing with a dash or a sign for no value, or an empty area', () => {
    for (const text of ['–', ' - ', '·', '■', '/', '\n  ', ''])
      expect(tells(text), text).toBe(false);
  });

  it('is looked at in every state with race control’s commands over a view', () => {
    const tower = pageSpecs.find(({ page }) => page === 'view-tower')!;
    const phases = tower.states
      .filter(({ login }) => login === 'race_control')
      .map(({ during }) => during ?? 'setup');
    expect(phases).toEqual(['setup', 'paused', 'over']);
  });
});

describe('what is there to see', () => {
  const plain = {
    page: false,
    width: 1,
    height: 1,
    overflow: 'hidden',
    display: 'block',
    clipPath: 'none',
  };

  it('is not text for screen readers only', () => {
    expect(tucked(plain)).toBe(true);
    expect(tucked({ ...plain, width: 80, height: 20, clipPath: 'inset(50%)' })).toBe(true);
    expect(tucked({ ...plain, width: 80, height: 20 })).toBe(false);
    expect(tucked({ ...plain, overflow: 'visible' })).toBe(false);
  });

  it('is all of a screen that stands fixed over an empty page', () => {
    expect(tucked({ ...plain, page: true, width: 1280, height: 0 })).toBe(false);
  });
});

describe('what stays in place while a page scrolls', () => {
  const window = { width: 1000, height: 1000 };

  it('crowds it with more than about a third of its height', () => {
    expect(crowds({ width: 900, height: 400 }, window, 3000)).toBe(40);
    expect(crowds({ width: 900, height: 300 }, window, 3000)).toBeNull();
    expect(crowds({ width: 400, height: 900 }, window, 3000)).toBeNull();
  });

  it('is in nobody’s way on a page that does not scroll', () => {
    expect(crowds({ width: 900, height: 600 }, window, 1000)).toBeNull();
  });
});

describe('the findings', () => {
  const raw = (changes: Partial<RawFinding>): RawFinding => ({
    check: 'touch',
    selector: 'td > button',
    text: 'Löschen',
    count: 1,
    value: 30,
    detail: '30×30 px',
    ...changes,
  });
  const shot = (page: string, state: string, size: string) => {
    const found = shotsOf(tierNames).find(
      (each) => each.page === page && each.state.name === state && sizeName(each.size) === size,
    );
    if (found === undefined) throw new Error(`no shot ${page} ${state} ${size}`);
    return found;
  };
  const measured = (page: string, state: string, size: string, ...findings: RawFinding[]) => {
    const taken = shot(page, state, size);
    return { shot: taken, picture: `${taken.file}.png`, findings } satisfies Measured;
  };

  it('weigh a touch target by its size', () => {
    expect(severityOf(raw({ value: 23 }), { demand: 'full' })).toBe('error');
    expect(severityOf(raw({ value: 24 }), { demand: 'full' })).toBe('hint');
  });

  it('weigh less where a page only has to be usable', () => {
    expect(severityOf(raw({ check: 'sideways' }), { demand: 'full' })).toBe('error');
    expect(severityOf(raw({ check: 'sideways' }), { demand: 'usable' })).toBe('warning');
    expect(severityOf(raw({ check: 'clipped' }), { demand: 'full' })).toBe('warning');
    expect(severityOf(raw({ check: 'clipped' }), { demand: 'usable' })).toBe('hint');
  });

  it('weigh something covered at its edge less, and scrolling where it is meant', () => {
    expect(severityOf(raw({ check: 'covered' }), { demand: 'full' })).toBe('error');
    expect(severityOf(raw({ check: 'covered', partly: true }), { demand: 'full' })).toBe('hint');
    expect(severityOf(raw({ check: 'scrolling' }), { demand: 'full' })).toBe('error');
    expect(severityOf(raw({ check: 'scrolling' }), { demand: 'full', scrolls: true })).toBe('hint');
  });

  it('are one for the same, as bad, at several states and sizes, the worst first', () => {
    const findings = mergeFindings([
      measured('drivers', 'list', '360x800', raw({ value: 30 })),
      measured('drivers', 'list', '390x844', raw({ value: 28, detail: '28×28 px' })),
      measured('drivers', 'new', '390x844', raw({ value: 20, detail: '20×20 px' })),
      measured('drivers', 'edit', '360x800', raw({ value: 30 }), raw({ check: 'sideways' })),
      measured('teams', 'list', '360x800', raw({ value: 30 })),
    ]);
    expect(findings.map(({ page, check, severity }) => [page, check, severity])).toEqual([
      ['drivers', 'sideways', 'error'],
      ['drivers', 'touch', 'error'],
      ['drivers', 'touch', 'hint'],
      ['teams', 'touch', 'hint'],
    ]);
    expect(findings[2].seen).toHaveLength(3);
    expect(worst(findings[2]).size).toBe('390x844');
  });

  it('say where they were seen, states with the same sizes together', () => {
    const seen = [
      { state: 'list', size: '360x800', value: 12 },
      { state: 'list', size: '390x844', value: 3 },
      { state: 'new', size: '360x800', value: 30 },
      { state: 'new', size: '390x844', value: 3 },
      { state: 'edit', size: '360x800', value: 7 },
    ];
    expect(seenAt(seen)).toBe('list, new: 360x800 (30), 390x844 (3); edit: 360x800 (7)');
    expect(seenAt(seen.slice(0, 3), true)).toBe(
      'list: 360x800 (12), 390x844 (3); new: 360x800 (30)',
    );
  });

  it('are in the report under their tier and page', () => {
    const all = [
      measured('drivers', 'list', '360x800', raw({ count: 3, text: 'a|b' })),
      measured('teams', 'list', '360x800'),
    ];
    const text = reportText(['A'], all, mergeFindings(all));
    expect(text).toContain('2 pages in 2 states at 1 sizes: 2 combinations');
    expect(text).toContain('| A | smartphone and large screen | 0 | 0 | 1 |');
    expect(text).toContain('### drivers\n\n- **hint** Small for a finger: `td > button` “a\\|b”');
    expect(text).toContain('3 alike: 30×30 px. Seen in list: 360x800 (30).');
    expect(text).toContain('### teams\n\nNothing found.');
    expect(text).not.toContain('Not taken');
    const failed = [{ file: 'A_cars_01-list_0360x0800', why: 'timed out' }];
    expect(reportText(['A'], all, [], failed)).toContain(
      '## Not taken\n\n- A_cars_01-list_0360x0800: timed out',
    );
  });
});
