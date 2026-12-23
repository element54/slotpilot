import { describe, expect, it, vi } from 'vitest';
import type { LayoutDetail, LayoutSummary } from '../api';
import { translate, type MessageKey, type Params } from '../i18n';
import { EDIT_MIN_WIDTH, MAX_NAME } from '../layoutEditor';
import { viewEntry, type ViewEntry } from '../views/directory';
import { builtinViewId } from '../views/viewIds';
import { builtinLayout, layoutToCopy } from './builtin';
import { starterLayout } from './format';
import {
  copyOfLayout,
  layoutActions,
  layoutPreview,
  layoutTemplates,
  loadLayouts,
  mayMakeAt,
  newLayout,
  templateCopy,
  type ListedLayout,
} from './tab';

const tv = builtinViewId('tv');
const t = (key: MessageKey, params?: Params) => translate('en', key, params);

function summary(id: string, changes: Partial<LayoutSummary> = {}): LayoutSummary {
  return {
    id,
    name: id,
    version: '1.0.0',
    enabled: true,
    own: true,
    variants: ['wide'],
    ...changes,
  };
}

function listed(id: string, changes: Partial<ListedLayout> = {}): ListedLayout {
  return { ...summary(id), layout: starterLayout(), ...changes };
}

const problem = { code: 'bad_manifest', detail: 'not JSON', file: 'extension.json' } as const;

describe('loading the layouts', () => {
  it('reads the layout of each usable one for its sketch', async () => {
    const detail = (id: string): LayoutDetail => ({
      id,
      name: id,
      version: '1.0.0',
      enabled: true,
      own: true,
      layout: starterLayout() as unknown as LayoutDetail['layout'],
      files: {},
      other_files: [],
    });
    const api = {
      layouts: vi.fn(async () => [
        summary('club-tv'),
        summary('broken', { problem, variants: [] }),
        summary('gone'),
      ]),
      layout: vi.fn(async (id: string) => {
        if (id === 'gone') throw new Error('deleted meanwhile');
        return detail(id);
      }),
    };
    const layouts = await loadLayouts(api);
    expect(api.layout.mock.calls.map(([id]) => id)).toEqual(['club-tv', 'gone']);
    expect(layouts.map((each) => [each.id, each.layout === null])).toEqual([
      ['club-tv', false],
      ['broken', true],
      ['gone', true],
    ]);
    expect(layouts[0]).toMatchObject({ enabled: true, variants: ['wide'] });
    expect(layouts[0].layout).toEqual(starterLayout());
  });

  it('keeps no layout it cannot read', async () => {
    const api = {
      layouts: async () => [summary('odd')],
      layout: async (id: string): Promise<LayoutDetail> => ({
        ...summary(id),
        version: '1.0.0',
        layout: { variants: {} } as unknown as LayoutDetail['layout'],
        files: {},
        other_files: [],
      }),
    };
    expect((await loadLayouts(api))[0].layout).toBeNull();
  });
});

describe('what the tab offers at a width', () => {
  const wide = EDIT_MIN_WIDTH;
  const narrow = EDIT_MIN_WIDTH - 1;

  it('makes, copies and deletes layouts only on wide screens', () => {
    expect(mayMakeAt(wide)).toBe(true);
    expect(mayMakeAt(narrow)).toBe(false);
    // Export and delete go by package, on the Installed tab.
    expect(layoutActions(listed('club'), wide, false)).toEqual(['preview', 'copy']);
    // A phone only looks: the list, a preview, on and off.
    expect(layoutActions(listed('club'), narrow, false)).toEqual(['preview']);
  });

  it('edits only where there is an editor, and only on wide screens', () => {
    expect(layoutActions(listed('club'), wide, true)).toEqual(['preview', 'edit', 'copy']);
    expect(layoutActions(listed('club'), narrow, true)).toEqual(['preview']);
  });

  it('edits only a layout of a package made with the editor, and copies the others', () => {
    const uploaded = listed('bundle/tv', { own: false });
    expect(layoutActions(uploaded, wide, true)).toEqual(['preview', 'copy']);
  });

  it('neither shows, edits nor copies a layout with a problem', () => {
    const broken = listed('broken', { problem, variants: [], layout: null });
    expect(layoutActions(broken, wide, true)).toEqual([]);
    expect(layoutActions(broken, narrow, true)).toEqual([]);
  });
});

describe('the templates', () => {
  it('are the views built in that are made of blocks, today the TV big screen, the tower, the cockpit, its columns, the sports gauges, the chronograph, the vintage board and the lane boards', () => {
    const templates = layoutTemplates();
    expect(templates.map((template) => template.id)).toEqual([
      tv,
      builtinViewId('tower'),
      builtinViewId('cockpit'),
      builtinViewId('columns'),
      builtinViewId('sport'),
      builtinViewId('chrono'),
      builtinViewId('vintage'),
      builtinViewId('boards'),
    ]);
    expect(templates[0].layout).toBe(builtinLayout('tv'));
    expect(templates[0].title).toEqual(viewEntry(tv)!.names.title);
    expect(templates[1].layout).toBe(builtinLayout('tower'));
    expect(templates[2].layout).toBe(builtinLayout('cockpit'));
    expect(templates[3].layout).toBe(builtinLayout('columns'));
    expect(templates[4].layout).toBe(builtinLayout('sport'));
    expect(templates[5].layout).toBe(builtinLayout('chrono'));
    expect(templates[6].layout).toBe(builtinLayout('vintage'));
    expect(templates[7].layout).toBe(builtinLayout('boards'));
  });

  it('leave out every entry without a layout', () => {
    const entries = [
      { ...viewEntry(tv)!, id: 'a' },
      { ...viewEntry(tv)!, id: 'b', layout: null },
    ] as ViewEntry[];
    expect(layoutTemplates(entries).map((template) => template.id)).toEqual(['a']);
  });
});

describe('making a layout', () => {
  it('starts a new one on the starter layout the service makes', () => {
    expect(newLayout(t)).toEqual({ name: 'New layout' });
  });

  it('copies one of one’s own with its images', () => {
    expect(copyOfLayout(t, { id: 'club-tv', name: 'Club TV' })).toEqual({
      name: 'Club TV (copy)',
      copy_of: 'club-tv',
    });
  });

  it('copies a view built in as its layout alone, without how it is drawn', () => {
    const [tv] = layoutTemplates();
    const made = templateCopy(t, 'en', tv);
    expect(made.name).toBe('TV big screen (copy)');
    expect(made.layout).toEqual(layoutToCopy(tv.layout));
    expect(made.layout).not.toHaveProperty('arrangement');
    expect(made.layout?.variants).not.toBe(tv.layout.layout.variants);
    const de = (key: MessageKey, params?: Params) => translate('de', key, params);
    expect(templateCopy(de, 'de', tv).name).toBe(
      de('layout_editor.copy_name', { name: de('view.design.tv') }),
    );
  });

  it('keeps the name of a copy within the longest name', () => {
    const long = 'L'.repeat(MAX_NAME);
    const { name } = copyOfLayout(t, { id: 'long', name: long });
    expect(Array.from(name)).toHaveLength(MAX_NAME);
    expect(name.endsWith(' (copy)')).toBe(true);
  });
});

describe('the preview of a layout', () => {
  const known = (id: string) => ({ id, kind: 'layout' }) as ViewEntry;

  it('shows a layout that is on as the race view displays show', () => {
    expect(layoutPreview(listed('club'), known)).toEqual({ kind: 'live', view: 'club' });
  });

  it('waits while displays do not have it yet', () => {
    expect(layoutPreview(listed('club'), () => null)).toEqual({ kind: 'waiting' });
  });

  it('cannot show one that is off or has a problem', () => {
    expect(layoutPreview(listed('club', { enabled: false }), known)).toEqual({ kind: 'off' });
    expect(layoutPreview(listed('broken', { problem, layout: null }), known)).toEqual({
      kind: 'problem',
    });
  });
});
