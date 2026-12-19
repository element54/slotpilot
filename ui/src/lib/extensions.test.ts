import { describe, expect, it, vi } from 'vitest';
import {
  ApiError,
  type Appearance,
  type CertificateDesignSummary,
  type Extension,
  type ExtensionPart,
  type Theme,
  type ThemeSummary,
} from './api';
import {
  PROBLEM_REASONS,
  areasUsing,
  certificateDeleteConsequence,
  certificateDesignName,
  choiceOf,
  chosenOf,
  deleteConsequence,
  extensionErrorText,
  languageOf,
  mayDelete,
  mayEdit,
  otherPackages,
  packageOf,
  partKinds,
  previewDesign,
  problemText,
  reasonOnlyText,
  themeChoices,
  themeDisplayUrl,
  themeName,
  unappliedAreas,
  uploadPackage,
} from './extensions';
import { translate, type Language, type MessageKey, type Params } from './i18n';

const tIn = (language: Language) => (key: MessageKey, params?: Params) =>
  translate(language, key, params);
const t = tIn('en');

function summary(id: string, changes: Partial<ThemeSummary> = {}): ThemeSummary {
  const builtin = changes.builtin ?? false;
  return { id, name: id, version: '1', builtin, own: !builtin, ...changes };
}

const themes: ThemeSummary[] = [
  summary('standard', { name: 'Standard', version: null, builtin: true }),
  summary('slotpilot-neon', { name: 'Neon', builtin: true }),
  summary('slotpilot-scanner', { name: 'Scanner', builtin: true }),
  summary('slotpilot-masters-of-the-circuit', {
    name: 'Masters of the Circuit',
    builtin: true,
  }),
  summary('club/colours', { name: 'Club colours' }),
  summary('broken/theme', {
    name: 'Broken',
    problem: { code: 'bad_color', detail: 'not hex', field: 'dark.accent' },
  }),
];

function theme(id: string): Theme {
  return {
    id,
    name: id,
    version: '1',
    builtin: false,
    light: {},
    dark: {},
    fonts: {},
    logo: { light: null, dark: null },
    background: { light: null, dark: null, fit: 'cover' },
  };
}

function appearance(
  chosen: Appearance['chosen'],
  display: string | null,
  shown: string | null,
): Appearance {
  return {
    display: display === null ? null : theme(display),
    interface: shown === null ? null : theme(shown),
    chosen,
    revision: 7,
  };
}

function extension(
  id: string,
  kind: ExtensionPart['kind'] | null = 'theme',
  changes: Partial<Extension> = {},
): Extension {
  return {
    id,
    name: id,
    version: '1',
    author: null,
    description: null,
    api: 1,
    size_bytes: 1000,
    parts: kind === null ? [] : [{ id: `${id}/${kind}`, kind, name: id }],
    counts: {
      themes: kind === 'theme' ? 1 : 0,
      layouts: kind === 'layout' ? 1 : 0,
      certificates: kind === 'certificate' ? 1 : 0,
      plugins: kind === 'plugin' ? 1 : 0,
    },
    own: false,
    plugins_approved: false,
    ...changes,
  };
}

describe('problem texts', () => {
  it('has a text for every reason, in every language', () => {
    for (const language of ['de', 'en'] as const) {
      for (const reason of PROBLEM_REASONS) {
        const text = problemText({ code: reason, detail: 'english detail' }, tIn(language));
        expect(text, `${language} ${reason}`).not.toBe('english detail');
        expect(text, `${language} ${reason}`).not.toContain('extensions.reason');
      }
    }
  });

  it('names the file and the value where the problem is', () => {
    expect(
      problemText(
        { code: 'forbidden_file', detail: 'a script', file: 'scripts/run.js' },
        tIn('en'),
      ),
    ).toBe('It holds a file no package may hold, such as a script. File: scripts/run.js.');
    expect(
      problemText(
        { code: 'bad_color', detail: 'not hex', file: 'extension.json', field: 'dark.accent' },
        tIn('de'),
      ),
    ).toBe(
      'Eine Farbe ist nicht hexadezimal (#rgb, #rrggbb oder #rrggbbaa). Datei: extension.json, Wert: dark.accent.',
    );
  });

  it('names no value for a kind it does not load', () => {
    expect(
      problemText({ code: 'kind_unsupported', detail: 'layout', field: 'kind' }, tIn('en')),
    ).toBe('This version of SlotPilot does not load its kind.');
  });

  it('falls back to the detail for a reason it does not know', () => {
    expect(problemText({ code: 'new_reason' as 'bad_id', detail: 'Something new.' }, t)).toBe(
      'Something new.',
    );
  });
});

describe('reasonOnlyText', () => {
  it('gives the reason alone, as a field shows it', () => {
    expect(reasonOnlyText(t, 'bad_color')).toBe(
      'A colour is not in hex (#rgb, #rrggbb or #rrggbbaa).',
    );
    expect(reasonOnlyText(t, 'from_a_newer_service')).toBeNull();
    expect(reasonOnlyText(t, undefined)).toBeNull();
  });
});

describe('extensionErrorText', () => {
  it('adds the reason, file and value to a refused package', () => {
    const error = new ApiError('extension_invalid', undefined, {
      reason: 'unsafe_path',
      file: '../evil.svg',
    });
    expect(extensionErrorText(error, t)).toBe(
      'The package breaks a rule of the package format. A path leaves the package or is a link. File: ../evil.svg.',
    );
  });

  it('adds the reason and value to a refused theme', () => {
    const error = new ApiError('theme_invalid', undefined, {
      reason: 'unknown_family',
      field: 'fonts.text.family',
    });
    expect(extensionErrorText(error, t)).toBe(
      'A value, the name or a file of the theme is not taken. A font family is neither built in nor given with its files. Value: fonts.text.family.',
    );
  });

  it('names the area of a theme that cannot be chosen', () => {
    const error = new ApiError('theme_unusable', undefined, {
      reason: 'bad_color',
      field: 'display',
    });
    expect(extensionErrorText(error, t)).toBe(
      'This theme has a problem and cannot be used. Area: Display. A colour is not in hex (#rgb, #rrggbb or #rrggbbaa).',
    );
  });

  it('says only the code without a reason, or with one it does not know', () => {
    expect(extensionErrorText(new ApiError('extension_kind_unsupported'), t)).toBe(
      t('api_error.extension_kind_unsupported'),
    );
    expect(
      extensionErrorText(new ApiError('extension_invalid', undefined, { reason: 'odd' }), t),
    ).toBe(t('api_error.extension_invalid'));
    expect(extensionErrorText(new Error('boom'), t)).toBe(t('api_error.internal'));
  });
});

describe('uploadPackage', () => {
  const zip = new Blob(['PK']);

  it('adds a new package without asking', async () => {
    const upload = vi.fn().mockResolvedValue(extension('club'));
    const ask = vi.fn();
    expect(await uploadPackage({ uploadExtension: upload }, zip, ask)).toEqual({
      kind: 'added',
      extension: extension('club'),
    });
    expect(upload).toHaveBeenCalledExactlyOnceWith(zip, false);
    expect(ask).not.toHaveBeenCalled();
  });

  it('asks before replacing one with the same id, then replaces it', async () => {
    const upload = vi
      .fn()
      .mockRejectedValueOnce(new ApiError('extension_exists'))
      .mockResolvedValueOnce(extension('club'));
    const ask = vi.fn().mockResolvedValue(true);
    expect(await uploadPackage({ uploadExtension: upload }, zip, ask)).toEqual({
      kind: 'replaced',
      extension: extension('club'),
    });
    expect(ask).toHaveBeenCalledOnce();
    expect(upload.mock.calls).toEqual([
      [zip, false],
      [zip, true],
    ]);
  });

  it('keeps the package there when the answer is no', async () => {
    const upload = vi.fn().mockRejectedValueOnce(new ApiError('extension_exists'));
    expect(await uploadPackage({ uploadExtension: upload }, zip, async () => false)).toEqual({
      kind: 'kept',
    });
    expect(upload).toHaveBeenCalledOnce();
  });

  it('passes on any other refusal', async () => {
    const refused = new ApiError('extension_invalid', undefined, { reason: 'not_a_zip' });
    const upload = vi.fn().mockRejectedValue(refused);
    await expect(uploadPackage({ uploadExtension: upload }, zip, async () => true)).rejects.toBe(
      refused,
    );
  });
});

describe('theme names', () => {
  it('translates the names of the built-in themes', () => {
    const de = tIn('de');
    expect(themes.map((theme) => themeName(theme, de))).toEqual([
      'Standard',
      'Neon',
      'Scanner',
      'Masters of the Circuit',
      'Club colours',
      'Broken',
    ]);
    expect(themeName(themes[0], t)).toBe('Standard');
  });

  it('keeps the name of a built-in theme it has no text for', () => {
    expect(themeName(summary('slotpilot-later', { name: 'Later', builtin: true }), t)).toBe(
      'Later',
    );
  });

  it('reads the language of the page, English if it is none of the app', () => {
    expect(languageOf('de')).toBe('de');
    expect(languageOf('en')).toBe('en');
    expect(languageOf('fr')).toBe('en');
    expect(languageOf('')).toBe('en');
  });
});

describe('choosing a theme per area', () => {
  it('offers the standard, the built-in themes and own ones without a problem', () => {
    expect(themeChoices(themes).map((theme) => theme.id)).toEqual([
      'standard',
      'slotpilot-neon',
      'slotpilot-scanner',
      'slotpilot-masters-of-the-circuit',
      'club/colours',
    ]);
  });

  it('fills the choice with what applies, the standard for none', () => {
    expect(choiceOf(appearance({ display: 'club', interface: null }, 'club', null))).toEqual({
      display: 'club',
      interface: 'standard',
    });
  });

  it('saves the standard as no theme', () => {
    expect(chosenOf({ display: 'standard', interface: 'slotpilot-neon' })).toEqual({
      display: null,
      interface: 'slotpilot-neon',
    });
  });

  it('warns of an area whose chosen theme does not apply', () => {
    expect(unappliedAreas(appearance({ display: 'club', interface: null }, 'club', null))).toEqual(
      [],
    );
    expect(
      unappliedAreas(appearance({ display: 'gone', interface: 'broken' }, null, null)),
    ).toEqual(['display', 'interface']);
  });

  it('shows the standard and no warning once the service dropped a deleted theme', () => {
    // Deleting a chosen theme sets its areas back to the standard.
    const after = appearance({ display: null, interface: null }, null, null);
    expect(unappliedAreas(after)).toEqual([]);
    expect(choiceOf(after)).toEqual({ display: 'standard', interface: 'standard' });
  });
});

describe('deleting a theme', () => {
  it('is not offered for the standard and the built-in themes', () => {
    expect(themes.filter(mayDelete).map((theme) => theme.id)).toEqual([
      'club/colours',
      'broken/theme',
    ]);
  });

  it('edits only own themes without a problem', () => {
    expect(themes.filter(mayEdit).map((theme) => theme.id)).toEqual(['club/colours']);
    // A theme of an uploaded package is copied, not edited.
    expect(mayEdit(summary('bundle/night', { own: false }))).toBe(false);
  });

  it('knows the package of a part', () => {
    expect(packageOf('club/colours')).toBe('club');
    expect(packageOf('slotpilot-neon')).toBe('slotpilot-neon');
  });

  it('names the areas that use it', () => {
    expect(areasUsing('club', { display: 'club', interface: null })).toEqual(['display']);
    expect(areasUsing('club', { display: 'club', interface: 'club' })).toEqual([
      'display',
      'interface',
    ]);
    expect(areasUsing('club', { display: null, interface: 'other' })).toEqual([]);
  });

  it('says what follows for those areas', () => {
    expect(deleteConsequence(t, [])).toBeUndefined();
    expect(deleteConsequence(t, ['interface'])).toBe(
      'The interface uses it and shows the standard look afterwards.',
    );
    expect(deleteConsequence(t, ['display', 'interface'])).toBe(
      'The display and the interface use it and show the standard look afterwards.',
    );
  });
});

const certificateDesigns: CertificateDesignSummary[] = [
  { id: 'club-frame/frame', name: 'Club frame', version: '1.0.0', own: true, page: 'landscape' },
  {
    id: 'old-frame/frame',
    name: 'Old frame',
    version: '0.1.0',
    own: false,
    problem: { code: 'missing_file', detail: 'gone', file: 'images/frame.svg' },
  },
  { id: 'upright/frame', name: 'Upright', version: '2.0.0', own: false, page: 'portrait' },
];

describe('otherPackages', () => {
  it('lists the packages that are no theme, layout, certificate design or plugin of the lists', () => {
    const list = [
      extension('broken'),
      extension('club'),
      extension('club-frame', 'certificate'),
      extension('old-frame', 'certificate', {
        problem: { code: 'missing_file', detail: 'gone', file: 'images/frame.svg' },
      }),
      extension('layout-big', 'layout'),
      extension('lap-board', 'plugin'),
      extension('mess', null, {
        name: null,
        version: null,
        api: null,
        problem: { code: 'bad_manifest', detail: 'not JSON', file: 'extension.json' },
      }),
      extension('slotpilot-neon', 'theme', {
        problem: { code: 'reserved_id', detail: 'reserved' },
      }),
    ];
    const layouts = [{ id: 'layout-big/layout' }];
    const plugins = [{ id: 'lap-board/plugin' }];
    expect(
      otherPackages(list, themes, certificateDesigns, layouts, plugins).map(
        (package_) => package_.id,
      ),
    ).toEqual(['mess', 'slotpilot-neon']);
  });
});

describe('partKinds', () => {
  it('names each kind of the parts of a package once, in the order of its lists', () => {
    const bundle = extension('club', 'theme', {
      parts: [
        { id: 'club/colours', kind: 'theme', name: 'Colours' },
        { id: 'club/tv', kind: 'layout', name: 'TV' },
        { id: 'club/tower', kind: 'layout', name: 'Tower' },
        { id: 'club/board', kind: 'plugin', name: 'Board' },
      ],
    });
    expect(partKinds(bundle)).toEqual(['theme', 'layout', 'plugin']);
    expect(partKinds(extension('mess', null))).toEqual([]);
  });
});

describe('certificate designs', () => {
  it('says when the design deleted is the one chosen for certificates', () => {
    expect(certificateDeleteConsequence(t, 'club-frame/frame', 'classic')).toBeUndefined();
    expect(certificateDeleteConsequence(t, 'club-frame/frame', null)).toBeUndefined();
    expect(certificateDeleteConsequence(t, 'club-frame/frame', 'club-frame/frame')).toBe(
      'It is the design chosen for certificates; afterwards they are offered in Classic.',
    );
    expect(certificateDeleteConsequence(tIn('de'), 'club-frame/frame', 'club-frame/frame')).toBe(
      'Es ist das gewählte Design für Urkunden; danach werden sie in Klassisch angeboten.',
    );
  });

  it('names the design chosen: a built-in one in the UI language, an own one as listed', () => {
    expect(certificateDesignName('retro', certificateDesigns, t)).toBe('Retro');
    expect(certificateDesignName('kids', certificateDesigns, tIn('de'))).toBe('Kinder');
    expect(certificateDesignName('club-frame/frame', certificateDesigns, t)).toBe('Club frame');
    expect(certificateDesignName('gone', certificateDesigns, t)).toBe('gone');
  });

  it('previews the design shown, else the chosen one, else the first without a problem', () => {
    expect(previewDesign(certificateDesigns, 'classic', null)).toBe('club-frame/frame');
    expect(previewDesign(certificateDesigns, 'upright/frame', null)).toBe('upright/frame');
    expect(previewDesign(certificateDesigns, 'upright/frame', 'club-frame/frame')).toBe(
      'club-frame/frame',
    );
    // One that is gone or has a problem is not shown.
    expect(previewDesign(certificateDesigns, 'old-frame/frame', 'gone')).toBe('club-frame/frame');
    expect(previewDesign(certificateDesigns.slice(1, 2), 'classic', null)).toBeNull();
    expect(previewDesign([], 'classic', 'club-frame/frame')).toBeNull();
  });

  it('tells the problems of any kind of package without naming one kind', () => {
    for (const language of ['de', 'en'] as const) {
      for (const reason of PROBLEM_REASONS) {
        const text = problemText({ code: reason, detail: 'detail' }, tIn(language));
        expect(text, `${language} ${reason}`).not.toMatch(/theme/i);
      }
    }
  });
});

describe('themeDisplayUrl', () => {
  it('opens a race view with the theme', () => {
    expect(themeDisplayUrl('club colours')).toBe('/view/slotpilot-tv?theme=club%20colours');
    expect(themeDisplayUrl('standard')).toBe('/view/slotpilot-tv?theme=standard');
  });
});
