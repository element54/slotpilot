import { describe, expect, it, vi } from 'vitest';
import type { FormDescription } from '../form/described';
import {
  blockOptions,
  formOptions,
  hasOwnSettings,
  linkOptions,
  optionsQuery,
  presetOptions,
  viewOptions,
  writtenOptions,
} from './options';
import {
  chooserDraft,
  parseRoute,
  presetSettings,
  viewFromPreset,
  viewUrl,
  type ViewSettings,
} from './route';
import { defaultView, viewEntries, viewEntry } from './directory';
import { stepDesign } from './switch';

/** Own settings of every kind a view may have, one in a group. */
const { description } = vi.hoisted(() => ({
  description: [
    { type: 'text', key: 'title', label: 'Title', default: 'Club', max_length: 12 },
    { type: 'number', key: 'laps', label: 'Laps', default: 5, min: 1, max: 20, step: 1 },
    {
      type: 'group',
      key: 'look',
      label: 'Look',
      fields: [
        {
          type: 'choice',
          key: 'size',
          label: 'Size',
          default: 'big',
          options: [
            { value: 'big', label: 'Big' },
            { value: 'small', label: 'Small' },
          ],
        },
        { type: 'color', key: 'tint', label: 'Tint', default: '#ff0000' },
        { type: 'switch', key: 'clock', label: 'Clock', default: true },
      ],
    },
  ] as FormDescription,
}));

// The first view of the directory gets the settings above, as a test
// entry: those built in have none.
vi.mock('./directory', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./directory')>();
  const first = actual.viewEntries()[0].id;
  const withSettings = (entry: ReturnType<typeof actual.viewEntry>) =>
    entry !== null && entry.id === first ? { ...entry, settings: description } : entry;
  return {
    ...actual,
    viewEntry: (id: string) => withSettings(actual.viewEntry(id)),
    viewEntries: () => actual.viewEntries().map((entry) => withSettings(entry)!),
    defaultView: () => withSettings(actual.defaultView())!,
  };
});

/** Fields of the kinds a view may not have. */
const otherKinds: FormDescription = [
  { type: 'font', key: 'face', label: 'Face', default: 'serif' },
  { type: 'image', key: 'picture', label: 'Picture' },
  { type: 'secret', key: 'token', label: 'Token' },
];

describe('viewOptions', () => {
  it('gives the defaults where nothing is given', () => {
    expect(viewOptions(description, {})).toEqual({
      title: 'Club',
      laps: 5,
      size: 'big',
      tint: '#ff0000',
      clock: true,
    });
    expect(viewOptions([], {})).toEqual({});
  });

  it('takes valid values, a number as a number', () => {
    expect(
      viewOptions(description, {
        title: 'Final',
        laps: '12',
        size: 'small',
        tint: '#00ff00',
        clock: 'off',
      }),
    ).toEqual({ title: 'Final', laps: 12, size: 'small', tint: '#00ff00', clock: false });
  });

  it('gives the default for an invalid value', () => {
    expect(
      viewOptions(description, {
        title: 'Far too long a title',
        laps: '30',
        size: 'huge',
        tint: 'red',
        clock: 'no',
      }),
    ).toEqual({ title: 'Club', laps: 5, size: 'big', tint: '#ff0000', clock: true });
    for (const clock of ['', 'true', 'false', 'On', '0']) {
      expect(viewOptions(description, { clock }).clock, clock).toBe(true);
    }
    expect(viewOptions(description, { laps: 'many' }).laps).toBe(5);
    expect(viewOptions(description, { laps: '2.5' }).laps).toBe(5);
    expect(viewOptions(description, { laps: '' }).laps).toBe(5);
  });

  it('leaves out what the description does not name', () => {
    expect(Object.keys(viewOptions(description, { other: 'x' }))).toEqual([
      'title',
      'laps',
      'size',
      'tint',
      'clock',
    ]);
  });

  it('takes no value for fonts, images and secrets', () => {
    expect(viewOptions(otherKinds, { face: 'monospace', picture: '/a.png', token: 'x' })).toEqual(
      viewOptions(otherKinds, {}),
    );
  });
});

describe('blockOptions', () => {
  it('gives the defaults where a layout gives nothing', () => {
    expect(blockOptions(description, {})).toEqual(viewOptions(description, {}));
  });

  it('takes texts, numbers and yes or no as a layout holds them', () => {
    expect(
      blockOptions(description, {
        title: 'Final',
        laps: 12,
        size: 'small',
        tint: '#00ff00',
        clock: false,
      }),
    ).toEqual({ title: 'Final', laps: 12, size: 'small', tint: '#00ff00', clock: false });
  });

  it('gives the default for a value of another kind or an invalid one', () => {
    expect(
      blockOptions(description, {
        title: 7,
        laps: '12',
        size: 'huge',
        tint: true,
        clock: 'off',
      }),
    ).toEqual(viewOptions(description, {}));
    expect(blockOptions(description, { laps: 30 }).laps).toBe(5);
    expect(blockOptions(description, { laps: Number.NaN }).laps).toBe(5);
    expect(blockOptions(description, { title: '' }).title).toBe('Club');
  });

  it('ignores keys the description does not name, and other kinds of field', () => {
    expect(Object.keys(blockOptions(description, { other: 'x' }))).toEqual(
      Object.keys(viewOptions(description, {})),
    );
    expect(blockOptions(otherKinds, { face: 'monospace', picture: '/a.png', token: 'x' })).toEqual(
      blockOptions(otherKinds, {}),
    );
  });
});

describe('linkOptions', () => {
  it('reads the o. parameters by key, as given', () => {
    const params = new URLSearchParams('lanes=1&o.title=Big%20Final&o.laps=7&o.tint=%2300ff00');
    expect(linkOptions(params)).toEqual({ title: 'Big Final', laps: '7', tint: '#00ff00' });
  });

  it('drops keys of another form and keeps the first of a key', () => {
    const params = new URLSearchParams(
      'o.Title=x&o.1st=x&o.=x&o.a-b=x&o.title=one&o.title=two&title=plain&' +
        `o.${'k'.repeat(33)}=x&o.${'k'.repeat(32)}=y`,
    );
    expect(linkOptions(params)).toEqual({ title: 'one', ['k'.repeat(32)]: 'y' });
  });

  it('is empty without any', () => {
    expect(linkOptions(new URLSearchParams('lanes=1,3&mode=dark'))).toEqual({});
  });
});

describe('writtenOptions and optionsQuery', () => {
  it('write only described keys whose value is valid and not the default', () => {
    const raw = {
      title: 'Club',
      laps: '07',
      size: 'huge',
      tint: '#00ff00',
      other: 'x',
    };
    expect(writtenOptions(description, raw)).toEqual({ laps: '7', tint: '#00ff00' });
    expect(optionsQuery(description, raw)).toEqual(['o.laps=7', 'o.tint=%2300ff00']);
  });

  it('write nothing for a view without own settings', () => {
    expect(writtenOptions([], { title: 'Final' })).toEqual({});
    expect(optionsQuery([], { title: 'Final' })).toEqual([]);
    expect(writtenOptions(otherKinds, { face: 'monospace', token: 'x' })).toEqual({});
  });

  it('encode what a link would not carry as it is', () => {
    const query = optionsQuery(description, { title: 'A&B=C #1+' });
    expect(query).toEqual(['o.title=A%26B%3DC%20%231%2B']);
    expect(linkOptions(new URLSearchParams(query.join('&')))).toEqual({ title: 'A&B=C #1+' });
  });
});

describe('presetOptions', () => {
  it('reads strings and numbers of keys of the right form', () => {
    expect(
      presetOptions({ title: 'Final', laps: 7, Bad: 'x', size: true, tint: null, list: [] }),
    ).toEqual({ title: 'Final', laps: '7' });
  });

  it('is empty for anything but an object', () => {
    for (const value of [undefined, null, 'x', 3, ['a']]) expect(presetOptions(value)).toEqual({});
  });
});

describe('hasOwnSettings', () => {
  it('holds for a description with a field', () => {
    expect(hasOwnSettings(description)).toBe(true);
    expect(hasOwnSettings([])).toBe(false);
    expect(hasOwnSettings([{ type: 'group', key: 'g', label: 'G', fields: [] }])).toBe(false);
  });

  it('holds for none of the views built in, so the chooser shows no section', async () => {
    const actual = await vi.importActual<typeof import('./directory')>('./directory');
    for (const entry of actual.viewEntries()) expect(hasOwnSettings(entry.settings)).toBe(false);
  });
});

describe('formOptions', () => {
  it('puts what the form holds into the options, as a link holds them', () => {
    const raw = { title: 'Final', other: 'kept' };
    const values = { ...viewOptions(description, raw), laps: 9, size: 'small' };
    expect(formOptions(description, values, raw)).toEqual({
      title: 'Final',
      laps: '9',
      size: 'small',
      other: 'kept',
    });
  });

  it('drops a default, an empty or an invalid value', () => {
    const raw = { title: 'Final', laps: '9', tint: '#00ff00' };
    const values = { title: 'Club', laps: null, size: 'big', tint: 'red' };
    expect(formOptions(description, values, raw)).toEqual({});
  });

  it('leaves the options alone for a view without own settings', () => {
    const raw = { title: 'Final' };
    expect(formOptions([], {}, raw)).toEqual(raw);
  });
});

describe('own settings in links and presets', () => {
  const view = defaultView().id;
  /** A view's settings with all else at its defaults. */
  const settings = (options: Record<string, string>): ViewSettings => ({
    ...viewFromPreset({ design: view }),
    options,
  });

  it('the test entry has them, those built in do not', () => {
    expect(viewEntry(view)?.settings).toBe(description);
    expect(viewEntries().filter((entry) => hasOwnSettings(entry.settings))).toHaveLength(1);
  });

  it('go through a link and back', () => {
    const shown = settings({ title: 'Final', laps: '12', size: 'small', tint: '#00ff00' });
    const url = viewUrl(shown);
    expect(url).toBe(`/view/${view}?o.title=Final&o.laps=12&o.size=small&o.tint=%2300ff00`);
    const [path, search] = url.split('?');
    const route = parseRoute(path, `?${search}`);
    expect(route).toEqual({ page: 'view', settings: shown });
  });

  it('carry a switch as on or off, only where it is not the default', () => {
    expect(viewUrl(settings({ clock: 'off' }))).toBe(`/view/${view}?o.clock=off`);
    expect(viewUrl(settings({ clock: 'on' }))).toBe(`/view/${view}`);
    const route = parseRoute(`/view/${view}`, '?o.clock=off');
    if (route.page !== 'view') throw new Error('no view');
    expect(viewOptions(description, route.settings.options).clock).toBe(false);
    const values = { ...viewOptions(description, {}), clock: false };
    expect(formOptions(description, values, {})).toEqual({ clock: 'off' });
    expect(formOptions(description, { clock: true }, { clock: 'off' })).toEqual({});
  });

  it('come after the frame settings in a link', () => {
    const url = viewUrl({ ...settings({ laps: '3' }), lanes: [0, 2], mode: 'dark' });
    expect(url).toBe(`/view/${view}?lanes=1,3&mode=dark&o.laps=3`);
  });

  it('leave out unknown keys, invalid values and defaults from a link', () => {
    const url = viewUrl(settings({ title: 'Club', laps: '99', size: 'huge', other: 'x' }));
    expect(url).toBe(`/view/${view}`);
  });

  it('are read from a link as given, kept for the arrow keys', () => {
    const route = parseRoute(`/view/${view}`, '?o.laps=3&o.other=x&o.Bad=y');
    if (route.page !== 'view') throw new Error('no view');
    expect(route.settings.options).toEqual({ laps: '3', other: 'x' });
    // The next view has no own settings: its link has none, but the raw
    // values stay and come back with the first view.
    const next = { ...route.settings, design: stepDesign(route.settings.design, 1) };
    expect(next.options).toEqual({ laps: '3', other: 'x' });
    expect(viewUrl(next)).toBe(`/view/${next.design}`);
    const back = { ...next, design: stepDesign(next.design, -1) };
    expect(viewUrl(back)).toBe(`/view/${view}?o.laps=3`);
  });

  it('start the chooser from a link', () => {
    expect(chooserDraft('?o.title=Final&o.9=x').options).toEqual({ title: 'Final' });
  });

  it('go through a preset and back', () => {
    const shown = settings({ title: 'Final', laps: '12', size: 'small', tint: '#00ff00' });
    const stored = JSON.parse(JSON.stringify(presetSettings(shown)));
    expect(stored.options).toEqual({ title: 'Final', laps: '12', size: 'small', tint: '#00ff00' });
    expect(viewFromPreset(stored)).toEqual(shown);
  });

  it('are stored in a preset only where they are not empty', () => {
    expect(presetSettings(settings({}))).not.toHaveProperty('options');
    expect(presetSettings(settings({ title: 'Club', other: 'x' }))).not.toHaveProperty('options');
    expect(presetSettings(settings({ laps: '3', other: 'x' })).options).toEqual({ laps: '3' });
  });

  it('are none for a preset without them', () => {
    expect(viewFromPreset({ design: view }).options).toEqual({});
    expect(viewFromPreset({ design: view, options: 'x' }).options).toEqual({});
    expect(viewFromPreset({ design: view, options: { laps: 3, Bad: 'x' } }).options).toEqual({
      laps: '3',
    });
  });
});
