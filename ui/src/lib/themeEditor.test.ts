import { describe, expect, it, vi } from 'vitest';
import { ApiError, type Theme, type ThemeChange, type ThemeSlot } from './api';
import { publicDesignValues } from './designValues';
import { allFields, formProblems, type FileValue } from './form/described';
import { EditorForm } from './editorForm.svelte';
import { discardQuestion, guardLeaving, leaveQuestion } from './leaveGuard';
import { translate, type Language, type MessageKey, type Params } from './i18n';
import {
  IMAGE_SLOTS,
  baseValuesOf,
  copyName,
  draftFrom,
  draftProblems,
  draftTheme,
  draftUrls,
  editorDescriptions,
  editorTabs,
  fieldPlace,
  fileSteps,
  refusalPlace,
  saveTheme,
  themeChange,
  trackLogoDraft,
  trackLogoOffer,
} from './themeEditor';

const tIn = (language: Language) => (key: MessageKey, params?: Params) =>
  translate(language, key, params);
const t = tIn('en');

const neonUrl = (path: string) => `/api/extensions/slotpilot-neon/files/${path}?v=0123abcd`;

/** A built-in theme as `GET /api/themes/<id>` gives it. */
function neon(): Theme {
  return {
    id: 'slotpilot-neon',
    name: 'Neon',
    version: '1.0.0',
    builtin: true,
    light: { bg: '#edf3fb', fg: '#0a1630', accent: '#0072a3' },
    dark: { bg: '#05070f', fg: '#e6f7ff', accent: '#22e6ff' },
    fonts: {
      text: { family: 'Jost', files: [] },
      numbers: {
        family: 'Club Mono',
        files: [
          { url: neonUrl('fonts/club-mono.woff2'), weight: '400', style: 'normal' },
          { url: neonUrl('fonts/club-mono-bold.woff2'), weight: '700', style: 'normal' },
        ],
      },
    },
    logo: { light: neonUrl('images/logo-light.svg'), dark: neonUrl('images/logo-dark.svg') },
    background: { light: neonUrl('images/background-light.webp'), dark: null, fit: 'contain' },
  };
}

/** The standard as `GET /api/themes/standard` gives it: empty. */
function standard(): Theme {
  return {
    id: 'standard',
    name: 'Standard',
    version: null,
    builtin: true,
    light: {},
    dark: {},
    fonts: {},
    logo: { light: null, dark: null },
    background: { light: null, dark: null, fit: 'cover' },
  };
}

const blob = (type = 'image/png') => new Blob(['x'], { type });

/** A file chosen in a field, as the field keeps it. */
function chosen(saved: string | null, url = 'blob:http://localhost/1234-abcd'): FileValue {
  return { saved, change: { kind: 'new', image: blob(), url } };
}

/** A fake of the service's theme calls, recording them in order. */
function fakeApi(created = 'club-colours') {
  const calls: string[] = [];
  const answer = (id: string): Theme => ({ ...standard(), id, name: id, builtin: false });
  const api = {
    createTheme: vi.fn(async (name: string, copyOf?: string | null) => {
      calls.push(`create ${name} ${copyOf ?? '-'}`);
      return answer(created);
    }),
    updateTheme: vi.fn(async (id: string, change: ThemeChange) => {
      calls.push(`update ${id} ${change.name}`);
      return answer(id);
    }),
    putThemeFile: vi.fn(async (id: string, slot: ThemeSlot) => {
      calls.push(`put ${id} ${slot}`);
      return answer(id);
    }),
    deleteThemeFile: vi.fn(async (id: string, slot: ThemeSlot) => {
      calls.push(`delete ${id} ${slot}`);
      return answer(id);
    }),
  };
  return { api, calls };
}

describe('the descriptions of the tabs', () => {
  const descriptions = editorDescriptions();

  it('has the tabs light, dark, fonts and images', () => {
    expect(editorTabs).toEqual(['light', 'dark', 'fonts', 'images']);
  });

  it('has every public colour in each colour scheme, the fonts once', () => {
    const colors = publicDesignValues.filter((value) => value.kind === 'color');
    for (const scheme of ['light', 'dark'] as const) {
      expect(allFields(descriptions[scheme]).map((field) => field.key)).toEqual(
        colors.map((value) => value.name),
      );
    }
    expect(allFields(descriptions.fonts).map((field) => field.key)).toEqual([
      'font-text',
      'font-numbers',
      'font-headings',
    ]);
  });

  it('has the logo and background per colour scheme and how it fills the page', () => {
    expect(allFields(descriptions.images).map((field) => field.key)).toEqual([
      ...IMAGE_SLOTS,
      'background-fit',
    ]);
  });

  it('labels every value and group in each language', () => {
    for (const language of ['de', 'en'] as const) {
      for (const tab of editorTabs) {
        for (const entry of descriptions[tab]) {
          const label = entry.label as Record<string, string>;
          expect(label[language], `${tab}.${entry.key}`).toBeTruthy();
          expect(label[language]).not.toContain('themes.editor');
          if (entry.type !== 'group') continue;
          for (const field of entry.fields) {
            const text = (field.label as Record<string, string>)[language];
            expect(text, `${tab}.${field.key}`).toBeTruthy();
            expect(text).not.toContain('themes.editor');
          }
        }
      }
    }
  });

  it('gives the groups of gauges and split-flap digits readable labels', () => {
    const groups = descriptions.light.map((group) => (group.label as Record<string, string>).en);
    expect(groups).toContain('Gauges');
    expect(groups).toContain('Split-flap digits (display only)');
  });

  it('shows the base values as placeholders, per colour scheme', () => {
    const bg = (scheme: 'light' | 'dark') =>
      allFields(descriptions[scheme]).find((field) => field.key === 'bg')?.placeholder;
    expect(bg('light')).toBe('#f1f5f9');
    expect(bg('dark')).toBe('#0b0f14');
    const leader = allFields(descriptions.light).find((field) => field.key === 'leader');
    expect((leader?.placeholder as Record<string, string>).en).toBe('The view decides');
  });

  it('names both areas’ base font where they differ', () => {
    const text = allFields(descriptions.fonts).find((field) => field.key === 'font-text');
    expect((text?.placeholder as Record<string, string>).en).toBe(
      'Inter, system-ui, sans-serif on the display, system-ui, sans-serif elsewhere',
    );
    const numbers = allFields(descriptions.fonts).find((field) => field.key === 'font-numbers');
    expect(numbers?.placeholder).toBe('JetBrains Mono, ui-monospace, monospace');
  });
});

describe('a draft from a theme', () => {
  it('is empty for a new theme and for a copy of the standard', () => {
    for (const draft of [draftFrom(null, 'Club'), draftFrom(standard(), 'Club')]) {
      expect(draft.name).toBe('Club');
      expect(Object.values(draft.light).every((value) => value === '')).toBe(true);
      expect(Object.values(draft.fonts).every((value) => value === null)).toBe(true);
      for (const slot of IMAGE_SLOTS) {
        expect(draft.images[slot]).toEqual({ saved: null, change: { kind: 'keep' } });
      }
      expect(draft.images['background-fit']).toBe('cover');
      expect(themeChange(draft)).toEqual({
        name: 'Club',
        light: {},
        dark: {},
        fonts: {},
        background: { fit: 'cover' },
      });
    }
  });

  it('holds a built-in theme’s values and files', () => {
    const draft = draftFrom(neon(), 'Neon (copy)');
    expect(draft.light.bg).toBe('#edf3fb');
    expect(draft.dark.accent).toBe('#22e6ff');
    expect(draft.light.surface).toBe('');
    expect(draft.fonts['font-text']).toEqual({ family: 'Jost', file: null });
    expect(draft.fonts['font-numbers']).toEqual({
      family: 'Club Mono',
      file: { saved: neonUrl('fonts/club-mono.woff2'), change: { kind: 'keep' } },
    });
    expect(draft.fonts['font-headings']).toBeNull();
    expect(draft.images['logo-dark']).toEqual({
      saved: neonUrl('images/logo-dark.svg'),
      change: { kind: 'keep' },
    });
    expect(draft.images['background-dark']).toEqual({ saved: null, change: { kind: 'keep' } });
    expect(draft.images['background-fit']).toBe('contain');
  });

  it('gives the theme back unchanged as a change', () => {
    expect(themeChange(draftFrom(neon(), 'Neon'))).toEqual({
      name: 'Neon',
      light: { bg: '#edf3fb', fg: '#0a1630', accent: '#0072a3' },
      dark: { bg: '#05070f', fg: '#e6f7ff', accent: '#22e6ff' },
      // A font with its files kept leaves them out: they stay.
      fonts: { text: { family: 'Jost', files: [] }, numbers: { family: 'Club Mono' } },
      background: { fit: 'contain' },
    });
    expect(fileSteps(draftFrom(neon(), 'Neon'))).toEqual([]);
  });

  it('names a copy', () => {
    expect(copyName(t, 'Neon')).toBe('Neon (copy)');
  });
});

describe('a draft as a theme for the preview', () => {
  it('has the values and files of the draft, new files at their blob: address', () => {
    const draft = draftFrom(neon(), 'Club');
    draft.light.accent = '#ff0000';
    draft.images['logo-light'] = chosen((draft.images['logo-light'] as FileValue).saved);
    draft.images['background-light'] = {
      saved: neonUrl('images/background-light.webp'),
      change: { kind: 'remove' },
    };
    const theme = draftTheme(draft, neon());
    expect(theme.id).toBe('draft');
    expect(theme.version).toBeNull();
    expect(theme.builtin).toBe(false);
    expect(theme.name).toBe('Club');
    expect(theme.light.accent).toBe('#ff0000');
    expect(theme.logo).toEqual({
      light: 'blob:http://localhost/1234-abcd',
      dark: neonUrl('images/logo-dark.svg'),
    });
    expect(theme.background).toEqual({ light: null, dark: null, fit: 'contain' });
    // A kept font keeps all its files.
    expect(theme.fonts.numbers.files).toHaveLength(2);
    expect(theme.fonts.text).toEqual({ family: 'Jost', files: [] });
  });

  it('shows a new font file at its blob: address', () => {
    const draft = draftFrom(null, 'Club');
    draft.fonts['font-headings'] = {
      family: 'Club Sans',
      file: chosen(null, 'blob:http://localhost/feed-0001'),
    };
    expect(draftTheme(draft, null).fonts.headings).toEqual({
      family: 'Club Sans',
      files: [{ url: 'blob:http://localhost/feed-0001', weight: null, style: null }],
    });
  });

  it('leaves out what is being typed, so the preview keeps showing the rest', () => {
    const draft = draftFrom(null, 'Club');
    draft.light.fg = '#12';
    draft.light.bg = '#123456';
    draft.fonts['font-text'] = { family: 'No Such Font', file: null };
    draft.fonts['font-numbers'] = {
      family: 'Club',
      file: { saved: null, change: { kind: 'keep' } },
    };
    const theme = draftTheme(draft, null);
    expect(theme.light).toEqual({ bg: '#123456' });
    expect(theme.fonts).toEqual({});
  });

  it('lists the blob: addresses it owns', () => {
    const draft = draftFrom(neon(), 'Club');
    draft.images['logo-dark'] = chosen(null, 'blob:http://localhost/aaaa');
    draft.fonts['font-text'] = { family: 'Club', file: chosen(null, 'blob:http://localhost/bbbb') };
    expect(draftUrls(draft).sort()).toEqual([
      'blob:http://localhost/aaaa',
      'blob:http://localhost/bbbb',
    ]);
  });
});

describe('back to the base', () => {
  it('empties the colours and fonts of a tab', () => {
    const draft = draftFrom(neon(), 'Club');
    const light = baseValuesOf('light', draft.light);
    expect(Object.values(light).every((value) => value === '')).toBe(true);
    const fonts = baseValuesOf('fonts', draft.fonts);
    expect(Object.values(fonts).every((value) => value === null)).toBe(true);
  });

  it('removes the images and fills the page again', () => {
    const draft = draftFrom(neon(), 'Club');
    draft.images['background-dark'] = chosen(null);
    const images = baseValuesOf('images', draft.images);
    expect(images['logo-light']).toEqual({
      saved: neonUrl('images/logo-light.svg'),
      change: { kind: 'remove' },
    });
    expect(images['background-dark']).toEqual({ saved: null, change: { kind: 'keep' } });
    expect(images['background-fit']).toBe('cover');
  });
});

describe('saving', () => {
  it('puts the files first, then the values', () => {
    const draft = draftFrom(neon(), 'Club');
    draft.images['logo-light'] = chosen(neonUrl('images/logo-light.svg'));
    draft.images['background-light'] = {
      saved: neonUrl('images/background-light.webp'),
      change: { kind: 'remove' },
    };
    // Removing what is not there sends nothing.
    draft.images['logo-dark'] = { saved: null, change: { kind: 'remove' } };
    draft.fonts['font-text'] = { family: 'Club Sans', file: chosen(null) };
    expect(fileSteps(draft).map((step) => `${step.kind} ${step.slot}`)).toEqual([
      'put logo-light',
      'delete background-light',
      'put font-text-0',
    ]);
    const font = fileSteps(draft)[2];
    expect(font.kind === 'put' && font.font).toEqual({ family: 'Club Sans' });
    // The new font is its one file, described anew.
    expect(themeChange(draft).fonts?.text).toEqual({ family: 'Club Sans', files: [{}] });
  });

  it('creates a copy of a built-in theme, then its files, then its values', async () => {
    const { api, calls } = fakeApi();
    const draft = draftFrom(neon(), 'Club');
    draft.light.accent = '#ff0000';
    draft.images['logo-dark'] = chosen(neonUrl('images/logo-dark.svg'));
    const created = vi.fn();
    const saved = await saveTheme(api, { editing: null, copyOf: 'slotpilot-neon' }, draft, created);
    expect(calls).toEqual([
      'create Club slotpilot-neon',
      'put club-colours logo-dark',
      'update club-colours Club',
    ]);
    expect(created).toHaveBeenCalledWith('club-colours');
    expect(saved.id).toBe('club-colours');
    expect(api.updateTheme.mock.calls[0][1].light).toEqual({
      bg: '#edf3fb',
      fg: '#0a1630',
      accent: '#ff0000',
    });
  });

  it('creates a new theme without a copy', async () => {
    const { api, calls } = fakeApi();
    await saveTheme(api, { editing: null, copyOf: null }, draftFrom(null, 'Club'));
    expect(calls).toEqual(['create Club -', 'update club-colours Club']);
  });

  it('changes a theme of one’s own in place', async () => {
    const { api, calls } = fakeApi();
    const draft = draftFrom({ ...neon(), id: 'club', builtin: false }, 'Club');
    draft.fonts['font-numbers'] = { family: 'Club Mono', file: chosen(neonUrl('x.woff2')) };
    await saveTheme(api, { editing: 'club', copyOf: null }, draft);
    expect(calls).toEqual(['put club font-numbers-0', 'update club Club']);
  });

  it('stops at a refused file, before the values', async () => {
    const { api, calls } = fakeApi();
    api.putThemeFile.mockRejectedValueOnce(
      new ApiError('theme_invalid', undefined, { reason: 'type_mismatch', field: 'logo.light' }),
    );
    const draft = draftFrom(null, 'Club');
    draft.images['logo-light'] = chosen(null);
    const created = vi.fn();
    await expect(saveTheme(api, { editing: null, copyOf: null }, draft, created)).rejects.toThrow(
      'theme_invalid',
    );
    expect(calls).toEqual(['create Club -']);
    // The theme exists now: saving again changes it.
    expect(created).toHaveBeenCalledWith('club-colours');
  });
});

describe('where a problem is', () => {
  it('finds the field the service names', () => {
    expect(fieldPlace('name')).toEqual({ tab: null, key: 'name' });
    expect(fieldPlace('dark.accent')).toEqual({ tab: 'dark', key: 'accent' });
    expect(fieldPlace('light.link')).toEqual({ tab: 'light', key: 'link' });
    expect(fieldPlace('fonts.text.family')).toEqual({ tab: 'fonts', key: 'font-text' });
    expect(fieldPlace('fonts.numbers.files[1]')).toEqual({ tab: 'fonts', key: 'font-numbers' });
    expect(fieldPlace('fonts.headings')).toEqual({ tab: 'fonts', key: 'font-headings' });
    expect(fieldPlace('logo.light')).toEqual({ tab: 'images', key: 'logo-light' });
    expect(fieldPlace('background.dark')).toEqual({ tab: 'images', key: 'background-dark' });
    expect(fieldPlace('background.fit')).toEqual({ tab: 'images', key: 'background-fit' });
    expect(fieldPlace('somewhere.else')).toBeNull();
    expect(fieldPlace(undefined)).toBeNull();
  });

  it('shows a refusal of theme_invalid at its field, with its reason', () => {
    const error = new ApiError('theme_invalid', undefined, {
      reason: 'bad_color',
      field: 'dark.accent',
    });
    expect(refusalPlace(error, t)).toEqual({
      tab: 'dark',
      key: 'accent',
      text: 'A colour is not in hex (#rgb, #rrggbb or #rrggbbaa).',
    });
    expect(refusalPlace(error, tIn('de'))?.text).toBe(
      translate('de', 'extensions.reason.bad_color'),
    );
  });

  it('gives the code’s text for a reason it does not know', () => {
    const error = new ApiError('theme_invalid', undefined, { reason: 'new', field: 'name' });
    expect(refusalPlace(error, t)).toEqual({
      tab: null,
      key: 'name',
      text: translate('en', 'api_error.theme_invalid'),
    });
  });

  it('has no place for other refusals', () => {
    expect(refusalPlace(new ApiError('builtin_theme'), t)).toBeNull();
    expect(refusalPlace(new Error('x'), t)).toBeNull();
    expect(
      refusalPlace(new ApiError('theme_invalid', undefined, { field: 'unknown.thing' }), t),
    ).toBeNull();
  });
});

describe('checks before saving', () => {
  it('finds none in a theme read', () => {
    expect(draftProblems(draftFrom(neon(), 'Neon'))).toEqual([]);
  });

  it('wants a name of 1 to 60 characters', () => {
    expect(draftProblems(draftFrom(null, ' '))).toEqual([
      { tab: null, key: 'name', reason: 'bad_manifest' },
    ]);
    expect(draftProblems(draftFrom(null, 'x'.repeat(61)))).toHaveLength(1);
  });

  it('finds a colour not in hex and a family neither bundled nor with a file', () => {
    const draft = draftFrom(null, 'Club');
    draft.dark.accent = 'blue';
    draft.fonts['font-text'] = { family: 'Club Sans', file: null };
    expect(draftProblems(draft)).toEqual([
      { tab: 'dark', key: 'accent', reason: 'bad_color' },
      { tab: 'fonts', key: 'font-text', reason: 'unknown_family' },
    ]);
  });

  it('agrees with the form’s own checks', () => {
    const descriptions = editorDescriptions();
    const draft = draftFrom(null, 'Club');
    draft.light.fg = '#12';
    expect(formProblems(descriptions.light, draft.light)).toHaveProperty('fg');
    expect(draftProblems(draft)).toEqual([{ tab: 'light', key: 'fg', reason: 'bad_color' }]);
  });
});

describe('the track logo as the logo', () => {
  it('is offered only when the active track profile has a logo', () => {
    expect(trackLogoOffer(null)).toBeNull();
    expect(trackLogoOffer({ id: 'club', logo: null })).toBeNull();
    expect(trackLogoOffer({ id: 'club track', logo: '/api/tracks/club%20track/logo?v=3' })).toBe(
      '/api/tracks/club%20track/logo',
    );
  });

  it('loads it as a draft of the field, which saving puts into the slot', async () => {
    const logo = new Blob(['<svg/>'], { type: 'image/svg+xml' });
    const fetcher = vi.fn(async () => new Response(logo, { status: 200 }));
    const draft = draftFrom(neon(), 'Club');
    const before = draft.images['logo-dark'] as FileValue;
    const next = await trackLogoDraft('/api/tracks/club/logo', before, fetcher, () => 'blob:x/1');
    expect(fetcher).toHaveBeenCalledWith('/api/tracks/club/logo', { credentials: 'same-origin' });
    expect(next.saved).toBe(before.saved);
    expect(next.change.kind).toBe('new');
    expect(next.change.kind === 'new' && next.change.url).toBe('blob:x/1');
    draft.images['logo-dark'] = next;

    const { api, calls } = fakeApi();
    await saveTheme(api, { editing: 'club', copyOf: null }, draft);
    expect(calls).toEqual(['put club logo-dark', 'update club Club']);
    expect(
      await (api.putThemeFile.mock.calls[0] as unknown as [string, string, Blob])[2].text(),
    ).toBe('<svg/>');
  });

  it('fails when the logo cannot be loaded', async () => {
    const fetcher = vi.fn(async () => new Response('', { status: 404 }));
    await expect(
      trackLogoDraft('/api/tracks/club/logo', { saved: null, change: { kind: 'keep' } }, fetcher),
    ).rejects.toThrow();
  });
});

describe('unsaved changes', () => {
  it('asks before leaving a changed draft, not an unchanged one', () => {
    let draft = draftFrom(neon(), 'Club');
    const form = new EditorForm(() => draft);
    const stop = guardLeaving({
      question: () => (form.dirty ? discardQuestion(t) : null),
      leave: () => form.giveUp(),
    });
    try {
      expect(leaveQuestion()).toBeNull();
      draft.dark.accent = '#ff0000';
      expect(leaveQuestion()).toEqual(discardQuestion(t));
      draft.dark.accent = '#22e6ff';
      expect(leaveQuestion()).toBeNull();
      // A file chosen is a change too.
      draft.images['logo-dark'] = chosen(null);
      expect(form.dirty).toBe(true);
      // Filled anew (e.g. once saved), nothing is lost.
      draft = draftFrom(neon(), 'Club');
      form.clean();
      expect(leaveQuestion()).toBeNull();
    } finally {
      stop();
    }
  });
});
