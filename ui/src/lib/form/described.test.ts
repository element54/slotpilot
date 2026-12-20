/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { bundledFonts } from '../bundledFonts';
import { designValues, publicDesignValues } from '../designValues';
import { translate } from '../i18n';
import { SETTING_KEY, settingsFit, viewSettingKinds } from '../views/directory';
import {
  acceptsFile,
  checkedFile,
  familyFromFileName,
  problemText,
  allFields,
  defaultValues,
  designValueForm,
  fieldProblem,
  fileProblem,
  fontFileKind,
  formProblems,
  formResult,
  formValues,
  hexColor,
  secretsStored,
  textIn,
  textInEveryLanguage,
  withOpacity,
  type ChoiceField,
  type ColorField,
  type DescribedField,
  type DescribedGroup,
  type FontField,
  type ImageField,
  type NumberField,
  type SecretField,
  type SwitchField,
  type TextField,
  type FileValue,
  type FontValue,
  type FormDescription,
} from './described';

const text: TextField = { key: 'name', type: 'text', label: 'Name', max_length: 5 };
const number: NumberField = {
  key: 'laps',
  type: 'number',
  label: 'Laps',
  min: 1,
  max: 10,
  step: 0.5,
  unit: 'laps',
};
const choice: ChoiceField = {
  key: 'mode',
  type: 'choice',
  label: 'Mode',
  options: [
    { value: 'a', label: 'A' },
    { value: 'b', label: { de: 'Be', en: 'Bee' } },
  ],
};
const color: ColorField = { key: 'accent', type: 'color', label: 'Accent' };
const alphaColor: ColorField = { key: 'veil', type: 'color', label: 'Veil', alpha: true };
const font: FontField = { key: 'font', type: 'font', label: 'Font' };
const image: ImageField = {
  key: 'logo',
  type: 'image',
  label: 'Logo',
  accept: 'image/png,.svg',
  max_bytes: 1000,
};
const secret: SecretField = { key: 'token', type: 'secret', label: 'Token' };
const toggle: SwitchField = { key: 'weather', type: 'switch', label: 'Weather' };

const keep = { kind: 'keep' } as const;
const noFile: FileValue = { saved: null, change: keep };

describe('textIn', () => {
  it('gives a plain text as it is', () => {
    expect(textIn('Name', 'de')).toBe('Name');
  });

  it('gives the text in the language', () => {
    expect(textIn({ de: 'Rufname', en: 'Nickname' }, 'de')).toBe('Rufname');
    expect(textIn({ de: 'Rufname', en: 'Nickname' }, 'en')).toBe('Nickname');
  });

  it('falls back to English, then to any language, then to nothing', () => {
    expect(textIn({ en: 'Nickname', fr: 'Surnom' }, 'de')).toBe('Nickname');
    expect(textIn({ fr: 'Surnom' }, 'de')).toBe('Surnom');
    expect(textIn({}, 'de')).toBe('');
    expect(textIn(undefined, 'de')).toBe('');
  });

  it('makes a text of the UI in every language', () => {
    expect(textInEveryLanguage('form.view_decides')).toEqual({
      de: translate('de', 'form.view_decides'),
      en: translate('en', 'form.view_decides'),
    });
  });
});

describe('defaultValues', () => {
  it('starts every kind empty without a default', () => {
    expect(defaultValues([text, number, choice, color, font, image, secret])).toEqual({
      name: '',
      laps: null,
      mode: '',
      accent: '',
      font: null,
      logo: noFile,
      token: '',
    });
  });

  it('takes the defaults given', () => {
    expect(
      defaultValues([
        { ...text, default: 'Max' },
        { ...number, default: 3 },
        { ...choice, default: 'b' },
        { ...color, default: '#ff0000' },
        { ...font, default: 'Inter' },
      ]),
    ).toEqual({
      name: 'Max',
      laps: 3,
      mode: 'b',
      accent: '#ff0000',
      font: { family: 'Inter', file: null },
    });
  });

  it('never has a default secret', () => {
    expect(defaultValues([{ ...secret, default: 'hunter2' } as DescribedField])).toEqual({
      token: '',
    });
  });

  it('takes the fields of groups too', () => {
    const groups: FormDescription = [
      { type: 'group', key: 'g', label: 'G', fields: [text, color] },
      number,
    ];
    expect(allFields(groups).map((field) => field.key)).toEqual(['name', 'accent', 'laps']);
    expect(Object.keys(defaultValues(groups))).toEqual(['name', 'accent', 'laps']);
  });
});

describe('formValues', () => {
  it('fills in what is given and defaults for the rest', () => {
    expect(
      formValues([text, number, choice, color], { name: 'Ann', laps: 4, mode: 'zzz' }),
    ).toEqual({ name: 'Ann', laps: 4, mode: '', accent: '' });
  });

  it('takes files and fonts by their addresses', () => {
    expect(
      formValues([image, font], {
        logo: '/api/x/logo.svg',
        font: { family: 'Club Sans', file: '/api/x/club.woff2' },
      }),
    ).toEqual({
      logo: { saved: '/api/x/logo.svg', change: keep },
      font: { family: 'Club Sans', file: { saved: '/api/x/club.woff2', change: keep } },
    });
    expect(formValues([font], { font: 'Jost' })).toEqual({
      font: { family: 'Jost', file: null },
    });
  });

  it('never puts a stored secret into the form', () => {
    expect(formValues([secret], { token: 'hunter2' })).toEqual({ token: '' });
    expect(secretsStored([secret, text], { token: 'hunter2', name: 'x' })).toEqual(['token']);
    expect(secretsStored([secret], { token: true })).toEqual(['token']);
    expect(secretsStored([secret], { token: '' })).toEqual([]);
    expect(secretsStored([secret], {})).toEqual([]);
  });
});

describe('fieldProblem', () => {
  it('asks for a required value of every kind', () => {
    for (const field of [text, number, choice, color, font, image, secret]) {
      const required = { ...field, required: true } as DescribedField;
      expect(fieldProblem(required, defaultValues([required])[field.key])).toEqual({
        code: 'required',
      });
    }
  });

  it('takes a required secret as given while one is stored', () => {
    expect(fieldProblem({ ...secret, required: true }, '', { stored: true })).toBeNull();
  });

  it('accepts any empty field that is not required', () => {
    for (const field of [text, number, choice, color, font, image, secret]) {
      expect(fieldProblem(field, defaultValues([field])[field.key])).toBeNull();
    }
  });

  it('keeps a text to its longest length in characters', () => {
    expect(fieldProblem(text, 'Hallo')).toBeNull();
    expect(fieldProblem(text, 'Hallo!')).toEqual({ code: 'too_long', params: { max: 5 } });
    expect(fieldProblem(text, '🏁🏁🏁🏁🏁')).toBeNull();
    expect(fieldProblem({ ...secret, max_length: 3 }, 'abcd')).toEqual({
      code: 'too_long',
      params: { max: 3 },
    });
  });

  it('keeps a number within its limits and steps', () => {
    expect(fieldProblem(number, 1)).toBeNull();
    expect(fieldProblem(number, 9.5)).toBeNull();
    expect(fieldProblem(number, 0.5)).toEqual({ code: 'below_min', params: { min: 1 } });
    expect(fieldProblem(number, 10.5)).toEqual({ code: 'above_max', params: { max: 10 } });
    expect(fieldProblem(number, 1.25)).toEqual({ code: 'step', params: { step: 0.5 } });
    expect(fieldProblem(number, Number.NaN)).toEqual({ code: 'not_a_number' });
    expect(fieldProblem({ ...number, min: 0.1, step: 0.1 }, 0.7)).toBeNull();
  });

  it('takes only colours in hex, with opacity where allowed', () => {
    expect(fieldProblem(color, '#abc')).toBeNull();
    expect(fieldProblem(color, '#A0B1C2')).toBeNull();
    expect(fieldProblem(color, '#a0b1c2cc')).toEqual({ code: 'no_opacity' });
    expect(fieldProblem(alphaColor, '#a0b1c2cc')).toBeNull();
    for (const wrong of ['abc', '#abcd', '#abcde', 'red', 'rgb(0 0 0)', '#ggg', '#a0b1c2c']) {
      expect(fieldProblem(alphaColor, wrong)).toEqual({ code: 'not_hex' });
    }
  });

  it('takes only one of the choices', () => {
    expect(fieldProblem(choice, 'b')).toBeNull();
    expect(fieldProblem(choice, 'c')).toEqual({ code: 'unknown_choice' });
  });

  it('takes a bundled or generic font, or an own one with a name and a file', () => {
    const named = (family: string, file: FileValue | null = null): FontValue => ({ family, file });
    expect(fieldProblem(font, named(bundledFonts[0].family))).toBeNull();
    expect(fieldProblem(font, named('serif'))).toBeNull();
    expect(fieldProblem(font, named('Comic Sans'))).toEqual({ code: 'unknown_font' });
    const file: FileValue = { saved: '/api/x/club.woff2', change: keep };
    expect(fieldProblem(font, named('Club Sans', file))).toBeNull();
    const familyProblem = { code: 'font_family', params: { font_family_chars: 60 } };
    expect(fieldProblem(font, named('Club "Sans"', file))).toEqual(familyProblem);
    expect(fieldProblem(font, named('', file))).toEqual(familyProblem);
    expect(fieldProblem(font, named('x'.repeat(61), file))).toEqual(familyProblem);
    expect(
      fieldProblem(font, named('Club Sans', { saved: '/x.woff2', change: { kind: 'remove' } })),
    ).toEqual({ code: 'font_file' });
    expect(fieldProblem({ ...font, files: false }, named('Club Sans', file))).toEqual({
      code: 'unknown_font',
    });
  });

  it('lists the problems of a whole form by key', () => {
    expect(
      formProblems([{ type: 'group', key: 'g', label: 'G', fields: [text, color] }, number], {
        name: 'too long',
        accent: '#abc',
        laps: 0,
      }),
    ).toEqual({
      name: { code: 'too_long', params: { max: 5 } },
      laps: { code: 'below_min', params: { min: 1 } },
    });
  });
});

describe('formResult', () => {
  it('gives the values set and leaves out the empty ones', () => {
    expect(
      formResult([text, number, choice, color, font, image], {
        name: 'Ann',
        laps: null,
        mode: 'a',
        accent: '',
        font: null,
        logo: noFile,
      }),
    ).toEqual({ name: 'Ann', mode: 'a' });
  });

  it('never gives a secret unless one was typed', () => {
    expect(formResult([secret], formValues([secret], { token: 'hunter2' }))).toEqual({});
    expect(formResult([secret], { token: 'new one' })).toEqual({ token: 'new one' });
  });

  it('gives a file that changes, also a removed one', () => {
    const removed: FileValue = { saved: '/a.png', change: { kind: 'remove' } };
    expect(formResult([image], { logo: removed })).toEqual({ logo: removed });
    const saved: FileValue = { saved: '/a.png', change: keep };
    expect(formResult([image], { logo: saved })).toEqual({ logo: saved });
  });
});

describe('switches', () => {
  it('are off without a default, else as their default says', () => {
    expect(defaultValues([toggle])).toEqual({ weather: false });
    expect(defaultValues([{ ...toggle, default: true }])).toEqual({ weather: true });
  });

  it('take a stored yes or no, the default for anything else', () => {
    const on = { ...toggle, default: true };
    expect(formValues([on], { weather: false })).toEqual({ weather: false });
    expect(formValues([toggle], { weather: true })).toEqual({ weather: true });
    for (const value of ['off', 0, null, 'true']) {
      expect(formValues([on], { weather: value })).toEqual({ weather: true });
    }
  });

  it('are never empty: off is a value, also where one is required', () => {
    expect(fieldProblem(toggle, false)).toBeNull();
    expect(fieldProblem({ ...toggle, required: true }, false)).toBeNull();
    expect(fieldProblem(toggle, true)).toBeNull();
    expect(fieldProblem(toggle, 'on' as unknown as boolean)).toEqual({ code: 'unknown_choice' });
  });

  it('give back on and off alike, so that off holds against a default of on', () => {
    const on = { ...toggle, default: true };
    expect(formResult([on], { weather: false })).toEqual({ weather: false });
    expect(formResult([toggle], { weather: true })).toEqual({ weather: true });
  });
});

describe('colours with opacity', () => {
  it('reads a hex colour as its colour and opacity', () => {
    expect(hexColor('#abc')).toEqual({ rgb: '#aabbcc', opacity: 1 });
    expect(hexColor('#A0B1C2')).toEqual({ rgb: '#a0b1c2', opacity: 1 });
    expect(hexColor('#a0b1c280')).toEqual({ rgb: '#a0b1c2', opacity: 128 / 255 });
    expect(hexColor('red')).toBeNull();
  });

  it('writes the opacity as the last two digits, none when opaque', () => {
    expect(withOpacity('#a0b1c2', 1)).toBe('#a0b1c2');
    expect(withOpacity('#a0b1c2', 0.5)).toBe('#a0b1c280');
    expect(withOpacity('#a0b1c2', 0)).toBe('#a0b1c200');
  });
});

describe('files', () => {
  it('matches a file against the kinds offered', () => {
    expect(acceptsFile('image/png,.svg', 'a.png', 'image/png')).toBe(true);
    expect(acceptsFile('image/png,.svg', 'a.SVG', 'image/svg+xml')).toBe(true);
    expect(acceptsFile('image/png,.svg', 'a.jpg', 'image/jpeg')).toBe(false);
    expect(acceptsFile('image/*', 'a.jpg', 'image/jpeg')).toBe(true);
    expect(acceptsFile(undefined, 'a.jpg', 'image/jpeg')).toBe(true);
  });

  it('tells a font file by its first bytes', () => {
    const head = (text: string) => new Uint8Array([...text].map((c) => c.charCodeAt(0)));
    expect(fontFileKind(head('wOF2xxxx'))).toBe('woff2');
    expect(fontFileKind(head('wOFFxxxx'))).toBe('woff');
    expect(fontFileKind(head('OTTOxxxx'))).toBe('otf');
    expect(fontFileKind(head('truexxxx'))).toBe('ttf');
    expect(fontFileKind(new Uint8Array([0, 1, 0, 0, 9]))).toBe('ttf');
    expect(fontFileKind(head('<svg'))).toBeNull();
  });

  it('refuses an image too large or of a kind not offered', () => {
    const png = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
    const jpeg = new Uint8Array([0xff, 0xd8, 0xff, 0xe0]);
    const svg = new Uint8Array([...'<svg>'].map((c) => c.charCodeAt(0)));
    expect(fileProblem(image, { name: 'a.png', type: 'image/png', size: 1000 }, png)).toBeNull();
    expect(fileProblem(image, { name: 'a.svg', type: '', size: 10 }, svg)).toBeNull();
    expect(fileProblem(image, { name: 'a.png', type: 'image/png', size: 1001 }, png)).toEqual({
      code: 'too_large',
      params: { mib: 0.001 },
    });
    expect(fileProblem(image, { name: 'a.jpg', type: 'image/jpeg', size: 10 }, jpeg)).toEqual({
      code: 'wrong_file',
    });
    // A file named .png that is none.
    expect(fileProblem(image, { name: 'a.png', type: 'image/png', size: 10 }, jpeg)).toEqual({
      code: 'wrong_file',
    });
  });

  it('refuses a font file too large or that is none', () => {
    const woff2 = new Uint8Array([...'wOF2'].map((c) => c.charCodeAt(0)));
    const sized = { ...font, max_bytes: 5 * 1024 * 1024 };
    const file = (size: number) => ({ name: 'a.woff2', type: '', size });
    expect(fileProblem(sized, file(100), woff2)).toBeNull();
    expect(fileProblem(sized, file(5 * 1024 * 1024 + 1), woff2)).toEqual({
      code: 'too_large',
      params: { mib: 5 },
    });
    expect(fileProblem(sized, file(100), new Uint8Array([1, 2, 3, 4]))).toEqual({
      code: 'wrong_file',
    });
  });
});

describe('designValueForm', () => {
  const groups = (form: FormDescription) => form as DescribedGroup[];

  it('has a field for every public colour, in the groups of the list', () => {
    const form = groups(designValueForm({ scheme: 'light', kinds: ['color'] }));
    const colours = publicDesignValues.filter((value) => value.kind === 'color');
    expect(allFields(form).map((field) => field.key)).toEqual(colours.map((value) => value.name));
    expect(form.map((group) => group.key)).toEqual([
      ...new Set(colours.map((value) => value.group)),
    ]);
    expect(form.every((group) => group.type === 'group' && group.fields.length > 0)).toBe(true);
    expect(allFields(form).every((field) => field.type === 'color' && field.alpha)).toBe(true);
  });

  it('never offers an internal value', () => {
    const keys = allFields(designValueForm({ scheme: 'dark' })).map((field) => field.key);
    for (const value of designValues.filter((value) => !value.public)) {
      expect(keys).not.toContain(value.name);
    }
  });

  it('shows the base value of the colour scheme as the placeholder', () => {
    const field = (scheme: 'light' | 'dark', key: string) =>
      allFields(designValueForm({ scheme })).find((field) => field.key === key);
    expect(field('light', 'accent')?.placeholder).toBe('#2563eb');
    expect(field('dark', 'accent')?.placeholder).toBe('#60a5fa');
    expect(field('dark', 'background-veil')?.placeholder).toBe('#000000b3');
  });

  it('shows the base of the area chosen, the other where it has none', () => {
    const font = (area: 'display' | 'interface') =>
      allFields(designValueForm({ scheme: 'light', area })).find(
        (field) => field.key === 'font-text',
      );
    expect(font('display')?.placeholder).toBe('Inter, system-ui, sans-serif');
    expect(font('interface')?.placeholder).toBe('system-ui, sans-serif');
    const veil = allFields(designValueForm({ scheme: 'light', area: 'interface' })).find(
      (field) => field.key === 'background-veil',
    );
    expect(veil?.placeholder).toBe('#ffffffb3');
  });

  it('says that the view decides a value without a base', () => {
    const leader = allFields(designValueForm({ scheme: 'dark' })).find(
      (field) => field.key === 'leader',
    );
    expect(designValues.find((value) => value.name === 'leader')?.base).toBeNull();
    expect(leader?.placeholder).toEqual(textInEveryLanguage('form.view_decides'));
  });

  it('names the value a base is made of', () => {
    const form = designValueForm({
      scheme: 'light',
      label: (value) => ({ de: `${value.name} de`, en: `${value.name} en` }),
    });
    const falseStart = allFields(form).find((field) => field.key === 'false-start');
    expect(falseStart?.placeholder).toEqual({
      de: translate('de', 'form.same_as', { name: 'button-danger de' }),
      en: translate('en', 'form.same_as', { name: 'button-danger en' }),
    });
    expect(falseStart?.label).toEqual({ de: 'false-start de', en: 'false-start en' });
  });

  it('has no placeholder for an image without a base', () => {
    const logo = allFields(designValueForm({ scheme: 'light', kinds: ['image'] })).find(
      (field) => field.key === 'logo-image',
    );
    expect(logo).toMatchObject({ type: 'image', placeholder: undefined });
    expect(logo?.type === 'image' && logo.max_bytes).toBe(10 * 1024 * 1024);
  });

  it('offers bundled fonts and own files for a font', () => {
    const fonts = allFields(designValueForm({ scheme: 'light', kinds: ['font'] }));
    expect(fonts.map((field) => field.key)).toEqual(['font-text', 'font-numbers', 'font-headings']);
    expect(fonts[0]).toMatchObject({ type: 'font', files: true, max_bytes: 5 * 1024 * 1024 });
  });

  it('labels values and groups by their names unless told otherwise', () => {
    const form = groups(designValueForm({ scheme: 'light', kinds: ['color'] }));
    expect(form[0].label).toBe('base');
    expect(form[0].fields[0].label).toBe('bg');
    const named = groups(
      designValueForm({ scheme: 'light', kinds: ['color'], groupLabel: (g) => `Group ${g}` }),
    );
    expect(named[0].label).toBe('Group base');
  });

  it('is plain data that survives JSON', () => {
    const form = designValueForm({ scheme: 'dark' });
    expect(JSON.parse(JSON.stringify(form))).toEqual(form);
  });
});

describe('choosing a file', () => {
  const svgField: ImageField = { key: 'logo', type: 'image', label: 'Logo' };
  const fontField: FontField = { key: 'font', type: 'font', label: 'Font', max_bytes: 1024 * 1024 };

  it('hands on an image as it is, an SVG drawing typed as one', async () => {
    const png = new File(
      [new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])],
      'a.png',
      {
        type: 'image/png',
      },
    );
    expect(await checkedFile(svgField, png)).toBe(png);
    const svg = new File(['<svg xmlns="http://www.w3.org/2000/svg"/>'], 'a.svg');
    const checked = await checkedFile(svgField, svg);
    expect(checked).toBeInstanceOf(Blob);
    expect((checked as Blob).type).toBe('image/svg+xml');
  });

  it('gives the problem of a file it refuses', async () => {
    expect(
      await checkedFile(fontField, new File(['wOF2', 'x'.repeat(1024 * 1024)], 'a.woff2')),
    ).toEqual({
      code: 'too_large',
      params: { mib: 1 },
    });
    expect(await checkedFile(fontField, new File(['nope'], 'a.woff2'))).toEqual({
      code: 'wrong_file',
    });
  });

  it('names an own font after its file', () => {
    expect(familyFromFileName('Club-Sans_Bold.woff2')).toBe('Club-Sans_Bold');
    expect(familyFromFileName('Clüb (Sans).ttf')).toBe('Clüb Sans');
    expect(familyFromFileName(`${'x'.repeat(70)}.otf`)).toBe('x'.repeat(60));
  });
});

describe('problemText', () => {
  it('says a problem in the language, numbers in its notation', () => {
    const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
      translate('de', key, params);
    expect(problemText(t, 'de', { code: 'step', params: { step: 0.5 } })).toBe(
      translate('de', 'form.problem.step', { step: '0,5' }),
    );
    expect(problemText(t, 'de', { code: 'required' })).toBe(
      translate('de', 'form.problem.required'),
    );
  });
});

// The service reads the forms a package describes (a plugin's settings and
// those of its views and blocks) by its own rules
// (crates/slotpilot-store/src/form.rs and plugin_file.rs); the UI shows
// them by these. Both must know the same kinds with the same keys.
describe('the forms of packages, as the service reads them', () => {
  const store = new URL('../../../../crates/slotpilot-store/src/', import.meta.url);
  const form = readFileSync(new URL('form.rs', store), 'utf8');
  const plugin = readFileSync(new URL('plugin_file.rs', store), 'utf8');
  const strings = (list: string) => [...list.matchAll(/"([^"]*)"/g)].map((match) => match[1]);

  /** The kinds the service knows, each with its keys besides the common
   * ones. */
  const rustKinds = new Map(
    [...form.matchAll(/FieldKind::(\w+) => "([a-z]+)",/g)].map(([, variant, name]) => {
      const keys = new RegExp(`FieldKind::${variant} => &\\[([^\\]]*)\\],`).exec(form);
      if (keys === null) throw new Error(`no keys of ${variant} in form.rs`);
      return [name, strings(keys[1])];
    }),
  );
  const rustList = (source: string, name: string) => {
    const list = new RegExp(`pub const ${name}: \\[[^\\]]*\\] = \\[([^\\]]*)\\];`).exec(source);
    if (list === null) throw new Error(`no ${name}`);
    return list[1];
  };
  const kindsOf = (name: string) =>
    [...rustList(plugin, name).matchAll(/FieldKind::(\w+)/g)].map(([, variant]) =>
      variant.toLowerCase(),
    );

  // Every key of each field's interface, so that a key added there fails
  // to compile until it is listed.
  const uiKeys: Record<string, Record<string, true>> = {
    text: {
      type: true,
      key: true,
      label: true,
      help: true,
      required: true,
      placeholder: true,
      default: true,
      max_length: true,
    } satisfies Record<keyof TextField, true>,
    number: {
      type: true,
      key: true,
      label: true,
      help: true,
      required: true,
      placeholder: true,
      default: true,
      min: true,
      max: true,
      step: true,
      unit: true,
    } satisfies Record<keyof NumberField, true>,
    choice: {
      type: true,
      key: true,
      label: true,
      help: true,
      required: true,
      placeholder: true,
      default: true,
      options: true,
    } satisfies Record<keyof ChoiceField, true>,
    color: {
      type: true,
      key: true,
      label: true,
      help: true,
      required: true,
      placeholder: true,
      default: true,
      alpha: true,
    } satisfies Record<keyof ColorField, true>,
    switch: {
      type: true,
      key: true,
      label: true,
      help: true,
      required: true,
      placeholder: true,
      default: true,
    } satisfies Record<keyof SwitchField, true>,
    secret: {
      type: true,
      key: true,
      label: true,
      help: true,
      required: true,
      placeholder: true,
      max_length: true,
    } satisfies Record<keyof SecretField, true>,
  };
  const groupKeys = {
    type: true,
    key: true,
    label: true,
    help: true,
    fields: true,
  } satisfies Record<keyof DescribedGroup, true>;

  it('know the same kinds, each with the same keys', () => {
    const common = strings(rustList(form, 'COMMON_KEYS'));
    expect([...rustKinds.keys()].sort()).toEqual(Object.keys(uiKeys).sort());
    for (const [kind, own] of rustKinds) {
      expect([...common, ...own].sort(), kind).toEqual(Object.keys(uiKeys[kind]).sort());
      expect(
        defaultValues([{ type: kind, key: 'a', label: 'A' } as DescribedField]).a,
        kind,
      ).not.toBeUndefined();
    }
    expect(strings(rustList(form, 'GROUP_KEYS')).sort()).toEqual(Object.keys(groupKeys).sort());
  });

  it("give views and blocks the kinds of a view's settings, with their keys", () => {
    expect(kindsOf('VIEW_SETTING_KINDS')).toEqual([...viewSettingKinds]);
    expect(kindsOf('SETTING_KINDS')).toEqual(['text', 'number', 'choice', 'switch', 'secret']);
    const limit = /pub const MAX_KEY_CHARS: usize = (\d+);/.exec(form);
    expect(SETTING_KEY.source).toBe(`^[a-z][a-z0-9_]{0,${Number(limit?.[1]) - 1}}$`);
  });

  it('take the settings of the examples of plugins as the service does', () => {
    const example = JSON.parse(
      readFileSync(
        new URL('../../../../schemas/examples/extension.v1.plugin.json', import.meta.url),
        'utf8',
      ),
    ) as {
      plugins: {
        settings: FormDescription;
        views: { settings?: FormDescription }[];
        blocks: { settings?: FormDescription }[];
      }[];
    };
    const [plugin] = example.plugins;
    const own = [...plugin!.views, ...plugin!.blocks].map((part) => part.settings ?? []);
    expect(own.some((settings) => settings.length > 0)).toBe(true);
    for (const settings of own) expect(settingsFit(settings)).toBe(true);
    for (const settings of [plugin!.settings, ...own]) {
      const values = defaultValues(settings);
      for (const field of allFields(settings)) {
        expect(fieldProblem(field, values[field.key]), field.key).toBeNull();
      }
    }
  });
});
