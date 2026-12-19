/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import file from '../../../schemas/slotpilot.design-values.json';
import {
  areas,
  baseValue,
  designValue,
  designValueGroups,
  designValueProblems,
  designValues,
  publicDesignValues,
  type Area,
} from './designValues';
import { viewEntries } from './views/directory';

// The root rules of app.css, read just far enough to tell which value a
// custom property has on <html> with a given `data-area` and `data-theme`:
// rules whose every selector is `:root` with attribute conditions
// (`[a='x']`, `:not([a='x'])`, `:where([a='x'])`), weighed by specificity
// and order as the browser does.

interface Condition {
  attribute: string;
  value: string;
  negated: boolean;
}

interface RootSelector {
  conditions: Condition[];
  specificity: number;
}

interface RootRule {
  selectors: RootSelector[];
  declarations: Map<string, string>;
  order: number;
}

const ROOT =
  /^:root((?:\[[a-z-]+='[a-z]+'\]|:not\(\[[a-z-]+='[a-z]+'\]\)|:where\(\[[a-z-]+='[a-z]+'\]\))*)$/;
const PART = /(:not\(|:where\()?\[([a-z-]+)='([a-z]+)'\]\)?/g;

function rootSelector(text: string): RootSelector | null {
  const match = ROOT.exec(text.trim());
  if (!match) return null;
  const conditions: Condition[] = [];
  // :root and each attribute count as a class; within :where() nothing.
  let specificity = 1;
  for (const part of match[1].matchAll(PART)) {
    conditions.push({ attribute: part[2], value: part[3], negated: part[1] === ':not(' });
    if (part[1] !== ':where(') specificity += 1;
  }
  return { conditions, specificity };
}

/** The top-level style rules of a stylesheet: selector text and body,
 * at-rules and rules with nested blocks left out. */
function topLevelRules(css: string): { selector: string; body: string }[] {
  const text = css.replace(/\/\*[\s\S]*?\*\//g, '');
  const rules: { selector: string; body: string }[] = [];
  let start = 0;
  let depth = 0;
  let open = 0;
  for (let i = 0; i < text.length; i += 1) {
    if (text[i] === '{') {
      if (depth === 0) open = i;
      depth += 1;
    } else if (text[i] === '}') {
      depth -= 1;
      if (depth === 0) {
        const selector = text.slice(start, open).trim();
        const body = text.slice(open + 1, i);
        if (!selector.startsWith('@') && !body.includes('{')) rules.push({ selector, body });
        start = i + 1;
      }
    }
  }
  return rules;
}

function rootRules(css: string): RootRule[] {
  const rules: RootRule[] = [];
  topLevelRules(css).forEach(({ selector, body }, order) => {
    const selectors = selector.split(',').map(rootSelector);
    if (selectors.some((s) => s === null)) return;
    const declarations = new Map<string, string>();
    for (const declaration of body.split(';')) {
      const colon = declaration.indexOf(':');
      if (colon < 0) continue;
      const property = declaration.slice(0, colon).trim();
      if (property.startsWith('--')) {
        declarations.set(
          property.slice(2),
          declaration
            .slice(colon + 1)
            .replace(/\s+/g, ' ')
            .trim(),
        );
      }
    }
    rules.push({ selectors: selectors as RootSelector[], declarations, order });
  });
  return rules;
}

type Attributes = Record<string, string | undefined>;

function matches(selector: RootSelector, attributes: Attributes): boolean {
  return selector.conditions.every(
    ({ attribute, value, negated }) => (attributes[attribute] === value) !== negated,
  );
}

/** The value `--<name>` has on <html> with these attributes, by app.css
 * alone; `undefined` when no rule sets it. */
function declared(rules: RootRule[], name: string, attributes: Attributes): string | undefined {
  let best: { specificity: number; order: number; value: string } | undefined;
  for (const rule of rules) {
    const value = rule.declarations.get(name);
    if (value === undefined) continue;
    const fitting = rule.selectors.filter((s) => matches(s, attributes));
    if (fitting.length === 0) continue;
    const specificity = Math.max(...fitting.map((s) => s.specificity));
    if (
      !best ||
      specificity > best.specificity ||
      (specificity === best.specificity && rule.order > best.order)
    ) {
      best = { specificity, order: rule.order, value };
    }
  }
  return best?.value;
}

// Read from disk: Vitest leaves stylesheets out, also with `?raw`.
const appCss = readFileSync(new URL('../app.css', import.meta.url), 'utf8');
const rules = rootRules(appCss);

/** Every way <html> may name an area and a colour scheme: no area is the
 * interface, no scheme is light. */
const states: { area: Area; scheme: 'light' | 'dark'; attributes: Attributes }[] = [];
for (const [area, names] of [
  ['interface', [undefined, 'interface']],
  ['display', ['display']],
] as const) {
  for (const [scheme, themes] of [
    ['light', [undefined, 'light']],
    ['dark', ['dark']],
  ] as const) {
    for (const name of names) {
      for (const theme of themes) {
        states.push({ area, scheme, attributes: { 'data-area': name, 'data-theme': theme } });
      }
    }
  }
}

describe('the design values', () => {
  it('are a valid list', () => {
    expect(designValueProblems(file)).toEqual([]);
  });

  it('refuse what is not a valid list', () => {
    const value = (changes: object) => ({
      ...file,
      values: [{ ...file.values[0], ...changes }],
    });
    expect(designValueProblems(null)).not.toEqual([]);
    expect(designValueProblems({ ...file, format: 'other' })).not.toEqual([]);
    expect(designValueProblems(value({ name: '--bg' }))).not.toEqual([]);
    expect(designValueProblems(value({ name: 'Bg' }))).not.toEqual([]);
    expect(designValueProblems(value({ kind: 'colour' }))).not.toEqual([]);
    expect(designValueProblems(value({ group: 'nowhere' }))).not.toEqual([]);
    expect(designValueProblems(value({ areas: [] }))).not.toEqual([]);
    expect(designValueProblems(value({ areas: ['print'] }))).not.toEqual([]);
    expect(designValueProblems(value({ areas: ['display', 'display'] }))).not.toEqual([]);
    expect(designValueProblems(value({ public: 'yes' }))).not.toEqual([]);
    expect(designValueProblems(value({ base: { light: '#fff' } }))).not.toEqual([]);
    expect(designValueProblems(value({ base: { light: '', dark: '#000' } }))).not.toEqual([]);
    expect(
      designValueProblems(value({ areas: ['interface'], base_display: { light: 'a', dark: 'b' } })),
    ).not.toEqual([]);
    expect(designValueProblems({ ...file, values: [file.values[0], file.values[0]] })).not.toEqual(
      [],
    );
  });

  it('are each defined in app.css with their base, per area and colour scheme', () => {
    const wrong: string[] = [];
    for (const value of designValues) {
      if (value.base === null) continue;
      for (const { area, scheme, attributes } of states) {
        const expected = value.areas.includes(area) ? baseValue(value, area, scheme) : undefined;
        const actual = declared(rules, value.name, attributes);
        if (actual !== (expected ?? undefined)) {
          wrong.push(`--${value.name} ${JSON.stringify(attributes)}: ${actual} ≠ ${expected}`);
        }
      }
    }
    expect(wrong).toEqual([]);
  });

  it('colour text links, without weight against a link that sets its own colour', () => {
    // Inside :where() the rule weighs nothing, as the browser's own colour
    // of links: every rule that colours a link (a.button, a page's own
    // links) still goes first.
    const rule = allRules(appCss).find(({ selector }) => selector.includes(':link'));
    expect(rule?.selector).toBe(':where(a:link, a:visited)');
    expect(rule?.body.trim()).toBe('color: var(--link);');
  });

  it('that the view decides are never defined in app.css', () => {
    const undecided = designValues.filter((value) => value.base === null);
    expect(undecided.map((value) => value.name)).toContain('leader');
    for (const value of undecided) {
      expect(appCss).not.toMatch(new RegExp(`--${value.name}\\s*:`));
    }
  });

  it('name every custom property app.css defines at the root', () => {
    const named = new Set(designValues.map((value) => value.name));
    const unnamed = rules
      .flatMap((rule) => [...rule.declarations.keys()])
      .filter((name) => !named.has(name));
    expect(unnamed).toEqual([]);
  });

  it('give the base of an area and a colour scheme', () => {
    const text = designValue('font-text')!;
    expect(baseValue(text, 'interface', 'dark')).toBe('system-ui, sans-serif');
    expect(baseValue(text, 'display', 'light')).toBe("'Inter', system-ui, sans-serif");
    expect(baseValue(designValue('bg')!, 'display', 'dark')).toBe('#0b0f14');
    expect(baseValue(designValue('leader')!, 'display', 'dark')).toBeNull();
    expect(baseValue(designValue('background-veil')!, 'interface', 'light')).toBeNull();
    expect(designValue('nothing')).toBeUndefined();
  });

  it('keep the public values a theme may set', () => {
    expect(publicDesignValues.map((value) => value.name)).toEqual([
      'bg',
      'surface',
      'fg',
      'muted',
      'faint',
      'border',
      'row-hover',
      'backdrop',
      'accent',
      'accent-fg',
      'link',
      'running-bg',
      'running-fg',
      'running-dot',
      'paused-bg',
      'paused-fg',
      'fastest',
      'personal-best',
      'slower',
      'highlight',
      'leader',
      'false-start',
      'button-danger',
      'button-danger-fg',
      'button-warning',
      'button-warning-fg',
      'fuel-ok',
      'fuel-low',
      'fuel-empty',
      'fuel-track',
      'background-image',
      'background-veil',
      'font-text',
      'font-numbers',
      'font-headings',
      'logo-image',
      'gauge-face',
      'gauge-ring',
      'gauge-label',
      'gauge-good',
      'gauge-bad',
      'flip-bg',
      'flip-fg',
      'flip-shade',
    ]);
    expect(designValueGroups).toContain('base');
    expect(areas).toEqual(['display', 'interface']);
  });
});

// Race views take their colours from the design values only. The few
// fixed colours left are listed here with the reason they stay.
const allowed: Record<string, string[]> = {
  // The sketches of the view chooser's tiles: four lane colours and a
  // gold, standing for whatever the track profile and the view show.
  'DesignPreview.svelte': ['#eab308', '#3b82f6', '#ef4444', '#22c55e', '#eab308'],
  // The bolt's white core in both colour schemes, and the canvas mask
  // that fades the rain's streaks (only its alpha counts).
  'RainOverlay.svelte': ["'#ffffff'", "'rgb(0 0 0 / 0%)'", "'rgb(0 0 0 / 100%)'"],
};

const views = import.meta.glob<string>('../views/**/*.{svelte,ts}', {
  query: '?raw',
  import: 'default',
  eager: true,
});

/** Every component of the UI, for what is global. */
const components = import.meta.glob<string>('../**/*.svelte', {
  query: '?raw',
  import: 'default',
  eager: true,
});

/** The global styles of the roots of the views drawn as the stack of
 * their blocks. */
const layoutRoots = readFileSync(new URL('../views/layoutRoots.css', import.meta.url), 'utf8');

const FIXED_COLOUR = /'?(?:#[0-9a-fA-F]{3,8}\b|(?:rgba?|hsla?)\([^)]*\))'?/g;

describe('the race views', () => {
  it('use no fixed colours but those allowed', () => {
    expect(Object.keys(views).length).toBeGreaterThan(20);
    const found: Record<string, string[]> = {};
    for (const [path, source] of Object.entries(views)) {
      const colours = [...source.matchAll(FIXED_COLOUR)].map((match) => match[0]);
      if (colours.length > 0) found[path.split('/').pop()!] = colours;
    }
    expect(layoutRoots.match(FIXED_COLOUR)).toBeNull();
    expect(found).toEqual(allowed);
  });
});

/** A component's own style: what stands in its `<style>`. */
function styleOf(source: string): string {
  return /<style>([\s\S]*?)<\/style>/.exec(source)?.[1] ?? '';
}

/** Every rule of a style with the declarations in its own body, also
 * those within `@media` and the like. */
function allRules(css: string): { selector: string; body: string }[] {
  const text = css.replace(/\/\*[\s\S]*?\*\//g, '');
  return [...text.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((match) => ({
    selector: match[1].trim(),
    body: match[2].replace(/\s+/g, ' '),
  }));
}

/** The class of the element a component's markup opens with, `null` when
 * it opens with another component (the result screens: their frame). */
function rootClass(source: string): string | null {
  const markup = source
    .slice(source.indexOf('</script>') + '</script>'.length)
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/<svelte:window[^>]*>/g, '')
    .trimStart();
  const tag = /^<([a-z][a-z0-9]*)\b[^>]*>/.exec(markup);
  if (!tag) return null;
  return /\bclass="([\w-]+)/.exec(tag[0])?.[1] ?? null;
}

const fileName = (path: string) => path.split('/').pop()!;

/** The race views and the screens that cover them; the view page and the
 * preset page only host them (their messages are `.view-message`). */
const screens = Object.entries(views).filter(
  ([path]) =>
    /(View|Screen|Frame)\.svelte$/.test(path) &&
    !['ViewPage.svelte', 'PresetView.svelte'].includes(fileName(path)),
);

// The chaos button's arm screen lies over everything: in the page's own
// colour, which a background image does not make transparent.
const opaque = ['ArmScreen.svelte'];

describe('the race views', () => {
  it('lay their root on the page background', () => {
    const wrong: string[] = [];
    let checked = 0;
    for (const [path, source] of screens) {
      const name = fileName(path);
      const root = rootClass(source);
      if (root === null || opaque.includes(name)) continue;
      checked += 1;
      const rule = allRules(styleOf(source)).find(({ selector }) =>
        selector.split(',').some((part) => part.trim() === `.${root}`),
      );
      if (!rule) wrong.push(`${name}: no rule for .${root}`);
      else if (!rule.body.includes('background: var(--page-bg)') || rule.body.includes('var(--bg)'))
        wrong.push(`${name}: .${root} {${rule.body}}`);
    }
    // The views drawn as the stack of their blocks: their roots' styles
    // are global ones.
    const roots = allRules(layoutRoots);
    for (const { id, layout } of viewEntries()) {
      if (layout?.arrangement !== 'stack') continue;
      checked += 1;
      const rule = roots.find(({ selector }) => selector === `.${layout.root}`);
      if (!rule) wrong.push(`${id}: no rule for .${layout.root}`);
      else if (!rule.body.includes('background: var(--page-bg)') || rule.body.includes('var(--bg)'))
        wrong.push(`${id}: .${layout.root} {${rule.body}}`);
    }
    expect(checked).toBeGreaterThanOrEqual(10);
    expect(wrong).toEqual([]);
    expect(appCss).toMatch(/\.view-message \{[^}]*background: var\(--page-bg\)/);
  });

  it('set the page background where they set their own', () => {
    const wrong: string[] = [];
    for (const [path, source] of Object.entries(views)) {
      for (const { selector, body } of allRules(styleOf(source))) {
        if (/--bg:/.test(body) && !/--page-bg:/.test(body)) {
          wrong.push(`${fileName(path)}: ${selector}`);
        }
      }
    }
    expect(wrong).toEqual([]);
    // The vintage board keeps its paper, also under a background image.
    const root = allRules(layoutRoots).find(({ selector }) => selector === '.vintage-view');
    expect(root?.body).toContain('--page-bg: var(--vintage-bg)');
  });

  it('read the leader colour only with their own as the fallback', () => {
    for (const [path, source] of Object.entries(views)) {
      const read = source.match(/--leader\b/g)?.length ?? 0;
      const withFallback = source.match(/var\(--leader, /g)?.length ?? 0;
      expect(withFallback, fileName(path)).toBe(read);
    }
    // The TV big screen shows the positions in its lane cards, a part of
    // their own.
    for (const name of [
      'blocks/LaneCards',
      'blocks/SportDials',
      'PhoneView',
      'blocks/CockpitCards',
      'blocks/CockpitColumns',
      'blocks/ChronoWatches',
      'blocks/TowerList',
    ]) {
      expect(views[`../views/${name}.svelte`], name).toContain('var(--leader, ');
    }
    // The vintage board has its own palette.
    for (const name of ['blocks/VintageBoard', 'blocks/VintageClock']) {
      expect(views[`../views/${name}.svelte`], name).toBeDefined();
      expect(views[`../views/${name}.svelte`], name).not.toContain('--leader');
    }
    // The winner screen's large P1 too, in the winner's lane without a
    // theme; on the vintage board its flip digit's colour goes first.
    expect(views['../views/WinnerScreen.svelte']).toContain(
      'color: var(--digit-fg, var(--leader, var(--lane-color, var(--fg))));',
    );
    const vintageFrame = allRules(styleOf(views['../views/ResultFrame.svelte'])).find(
      ({ selector }) => selector === '.screen.vintage',
    );
    expect(vintageFrame?.body).toContain('--digit-fg: var(--vintage-digit-fg)');
  });

  it('give the roots of their stacks classes no other element has', () => {
    // A root's styles are global: an element of another view or screen
    // with the same class would take them too (the winner screen in the
    // vintage look is `.screen.vintage`).
    const roots = viewEntries().flatMap(({ layout }) =>
      layout?.arrangement === 'stack' && layout.root ? [layout.root] : [],
    );
    expect(roots.length).toBeGreaterThanOrEqual(7);
    const wrong: string[] = [];
    for (const [path, source] of Object.entries(components)) {
      for (const root of roots) {
        const word = `(?<![\\w-])${root}(?![\\w-])`;
        const markup = new RegExp(`class(?::${root}\\b|="[^"]*${word})`);
        const style = new RegExp(`\\.${root}(?![\\w-])`);
        if (markup.test(source) || style.test(styleOf(source))) {
          wrong.push(`${fileName(path)}: .${root}`);
        }
      }
    }
    expect(wrong).toEqual([]);
  });

  it('take no value from the lane colour at their root', () => {
    // --lane-color is set per lane or entry, further down: a custom property
    // made of it at the root would be worked out there, without it.
    const wrong: string[] = [];
    let checked = 0;
    for (const [path, source] of screens) {
      const root = rootClass(source);
      if (root === null) continue;
      checked += 1;
      for (const { selector, body } of allRules(styleOf(source))) {
        const atRoot = selector
          .split(',')
          .some((part) => new RegExp(`^\\.${root}(?![\\w-])[^\\s>+~]*$`).test(part.trim()));
        if (atRoot && /--[\w-]+:[^;]*var\(--lane-color\b/.test(body)) {
          wrong.push(`${fileName(path)}: ${selector}`);
        }
      }
    }
    // The roots of the views drawn as the stack of their blocks.
    const roots = allRules(layoutRoots);
    for (const { id, layout } of viewEntries()) {
      if (layout?.arrangement !== 'stack') continue;
      checked += 1;
      for (const { selector, body } of roots) {
        if (selector === `.${layout.root}` && /--[\w-]+:[^;]*var\(--lane-color\b/.test(body)) {
          wrong.push(`${id}: ${selector}`);
        }
      }
    }
    expect(checked).toBeGreaterThanOrEqual(10);
    expect(wrong).toEqual([]);
  });
});
