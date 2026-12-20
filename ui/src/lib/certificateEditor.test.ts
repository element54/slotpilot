import { describe, expect, it, vi } from 'vitest';
import {
  ApiError,
  type CertificateDesignChange,
  type CertificateDesignDetail,
  type CertificateField,
  type CertificateLayout,
} from './api';
import { MAX_FIELDS, fieldKinds } from './certificateDesign/validate';
import { translate, type Language, type MessageKey, type Params } from './i18n';
import {
  HANDLES,
  addField,
  addImageField,
  copyName,
  editorField,
  fieldForm,
  fieldName,
  fieldValue,
  fieldPlace,
  formKeyOf,
  lowContrastFields,
  setFontFile,
  withFieldValue,
  addFontFile,
  canAddField,
  designChange,
  dragFrame,
  draftDetail,
  fieldAt,
  frameLabel,
  handleAt,
  handleCursor,
  handlePoint,
  draftProblems,
  draftFrom,
  draftUrls,
  fileSteps,
  fileUrl,
  moveField,
  moveFrame,
  mmToPx,
  namedPaths,
  newField,
  nudgeFrame,
  pickAt,
  pxToMm,
  refusalPlace,
  removeField,
  removeFont,
  removeFontFile,
  replaceField,
  resizeFrame,
  sampleCertificate,
  saveDesign,
  setBackground,
  setFieldImage,
  setLogo,
  starterDraft,
  tidyFiles,
  withKind,
  withPage,
  framed,
  type CertificateDraft,
  type Frame,
} from './certificateEditor';

const tIn = (language: Language) => (key: MessageKey, params?: Params) =>
  translate(language, key, params);
const t = tIn('en');

const fileAddress = (path: string) => `/api/extensions/club-frame/files/${path}?v=0123abcd`;

const textStyle = {
  font: { family: 'Inter', weight: 400, style: 'normal' as const },
  size: 20,
  min_size: 10,
  wrap_size: 10,
  color: '#000000',
  align: 'center' as const,
  valign: 'middle' as const,
  line_height: 1.15,
  letter_spacing: 0,
  balance_spacing: true,
  uppercase: false,
};

/** A design of one's own as `GET /api/certificate-designs/club-frame`
 * gives it: a background, a logo, a font of its own and an image. */
function clubFrame(): CertificateDesignDetail {
  return {
    id: 'club-frame/frame',
    name: 'Club frame',
    version: '1.0.0',
    own: true,
    design: {
      page: 'landscape',
      paper: '#ffffff',
      background: { file: 'images/frame.svg' },
      logo: 'images/club.svg',
      fonts: [
        {
          family: 'Club Serif',
          files: [{ file: 'fonts/club-serif.woff2', weight: '400 700', style: 'normal' }],
        },
      ],
      fields: [
        {
          kind: 'text',
          text: 'Certificate',
          x: 20,
          y: 18,
          width: 257,
          height: 24,
          rotate: 0,
          ...textStyle,
        },
        { kind: 'name', x: 30, y: 85, width: 237, height: 20, rotate: 0, ...textStyle },
        {
          kind: 'image',
          file: 'images/sponsor.png',
          x: 120,
          y: 170,
          width: 50,
          height: 25,
          rotate: 0,
          fit: 'contain',
          align: 'center',
          valign: 'middle',
        },
      ],
    },
    files: {
      'images/frame.svg': fileAddress('images/frame.svg'),
      'images/club.svg': fileAddress('images/club.svg'),
      'fonts/club-serif.woff2': fileAddress('fonts/club-serif.woff2'),
      'images/sponsor.png': fileAddress('images/sponsor.png'),
    },
    other_files: [],
  };
}

const png = () => new Blob(['png'], { type: 'image/png' });
const svg = () => new Blob(['<svg/>'], { type: 'image/svg+xml' });

/** Gives `blob:` addresses one after the other, as the browser would. */
function objectUrls() {
  let count = 0;
  return vi.fn(() => `blob:http://localhost/${++count}`);
}

/** A fake of the service's certificate design calls, recording them in
 * order. */
function fakeApi(created = 'club-frame-2') {
  const calls: string[] = [];
  const answer = (id: string): CertificateDesignDetail => ({ ...clubFrame(), id });
  const api = {
    createCertificateDesign: vi.fn(async (name: string, copyOf?: string | null) => {
      calls.push(`create ${name} ${copyOf ?? '-'}`);
      return answer(created);
    }),
    updateCertificateDesign: vi.fn(async (id: string, change: CertificateDesignChange) => {
      calls.push(`update ${id} ${change.name}`);
      return answer(id);
    }),
    putCertificateFile: vi.fn(async (id: string, path: string, _file: Blob) => {
      calls.push(`put ${id} ${path}`);
      return answer(id);
    }),
    deleteCertificateFile: vi.fn(async (id: string, path: string) => {
      calls.push(`delete ${id} ${path}`);
      return answer(id);
    }),
  };
  return { api, calls };
}

const invalid = (details: { reason?: string; field?: string; file?: string }) =>
  new ApiError('certificate_design_invalid', undefined, details);

describe('a draft and the design', () => {
  it('holds the design, its name and where its files are', () => {
    const draft = draftFrom(clubFrame(), 'Club frame (copy)');
    expect(draft.name).toBe('Club frame (copy)');
    expect(draft.design).toEqual(clubFrame().design);
    expect(draft.saved).toEqual(clubFrame().files);
    expect(draft.added).toEqual({});
    // A copy of its own, not the detail's.
    const detail = clubFrame();
    draftFrom(detail, 'x').design.fields.pop();
    expect(detail.design.fields).toHaveLength(3);
  });

  it('gives the design back unchanged as a change, paths and all', () => {
    const change = designChange(draftFrom(clubFrame(), ' Club frame '));
    expect(change).toEqual({ name: 'Club frame', design: clubFrame().design });
    expect(fileSteps(draftFrom(clubFrame(), 'Club frame'))).toEqual([]);
  });

  it('starts a new one on the starter layout', () => {
    const draft = starterDraft('Club', t);
    expect(draft.name).toBe('Club');
    expect(draft.design.page).toBe('portrait');
    expect(draft.design.paper).toBe('#ffffff');
    expect(draft.design.background).toBeUndefined();
    expect(draft.design.fonts).toEqual([]);
    expect(draft.design.fields.map((field) => field.kind)).toEqual([
      'logo',
      'text',
      'event',
      'place',
      'name',
      'drivers',
      'car',
      'values',
      'location',
      'date',
      'signature',
    ]);
    const title = draft.design.fields[1];
    expect(title.kind === 'text' && title.text).toBe('Certificate');
    expect(starterDraft('Club', tIn('de')).design.fields[1]).toMatchObject({ text: 'Urkunde' });
    expect(draft.saved).toEqual({});
  });

  it('lists the paths its design names', () => {
    expect(namedPaths(clubFrame().design)).toEqual([
      'images/frame.svg',
      'images/club.svg',
      'fonts/club-serif.woff2',
      'images/sponsor.png',
    ]);
    // A value's icon too, each path once.
    const design = clubFrame().design;
    const values = {
      kind: 'values',
      x: 10,
      y: 10,
      width: 100,
      height: 20,
      size: 12,
      per_value: { best: { weight: 1, icon: 'images/bolt.svg' }, laps: { weight: 1 } },
    } as unknown as CertificateField;
    expect(namedPaths({ ...design, fields: [...design.fields, values] }).slice(-2)).toEqual([
      'images/sponsor.png',
      'images/bolt.svg',
    ]);
  });
});

describe('files of a draft', () => {
  it('puts a new background beside the saved one, at a path of its own', () => {
    const objectUrl = objectUrls();
    const draft = setBackground(draftFrom(clubFrame(), 'Club'), png(), objectUrl);
    expect(draft.design.background).toEqual({ file: 'images/background.png' });
    expect(fileUrl(draft, 'images/background.png')).toBe('blob:http://localhost/1');
    // The saved one is still served until the design is saved.
    expect(fileUrl(draft, 'images/frame.svg')).toBe(fileAddress('images/frame.svg'));
    expect(fileUrl(draft, 'images/none.png')).toBeNull();
  });

  it('never takes a path a file has already, in any case', () => {
    const detail = clubFrame();
    detail.files['images/Logo.svg'] = fileAddress('images/Logo.svg');
    let draft = setLogo(draftFrom(detail, 'Club'), svg(), objectUrls());
    expect(draft.design.logo).toBe('images/logo-2.svg');
    draft = setLogo(draft, svg(), objectUrls());
    expect(draft.design.logo).toBe('images/logo-3.svg');
  });

  it('takes the extension from the file’s name, else from its type', () => {
    const draft = draftFrom(clubFrame(), 'Club');
    const named = new File(['x'], 'Sponsor Logo.JPEG', { type: 'image/jpeg' });
    expect(setFieldImage(draft, 2, named, objectUrls()).design.fields[2]).toMatchObject({
      file: 'images/sponsor-logo.jpeg',
    });
    const unnamed = new Blob(['x'], { type: 'image/webp' });
    expect(setFieldImage(draft, 2, unnamed, objectUrls()).design.fields[2]).toMatchObject({
      file: 'images/image.webp',
    });
    // Windows would take a file named after a device for the device.
    for (const name of ['AUX.png', 'com3.png', 'nul.png']) {
      const device = new File(['x'], name, { type: 'image/png' });
      expect(setFieldImage(draft, 2, device, objectUrls()).design.fields[2]).toMatchObject({
        file: 'images/image.png',
      });
    }
    const console = new File(['x'], 'console.png', { type: 'image/png' });
    expect(setFieldImage(draft, 2, console, objectUrls()).design.fields[2]).toMatchObject({
      file: 'images/console.png',
    });
    // Only an image field takes an image.
    expect(setFieldImage(draft, 0, unnamed, objectUrls())).toBe(draft);
  });

  it('removes the background and the logo', () => {
    const draft = setLogo(setBackground(draftFrom(clubFrame(), 'Club'), null), null);
    expect(draft.design.background).toBeUndefined();
    expect(draft.design.logo).toBeUndefined();
    expect('background' in draft.design).toBe(false);
  });

  it('adds font files to a family of its own, new or known', () => {
    const objectUrl = objectUrls();
    let draft = draftFrom(clubFrame(), 'Club');
    draft = addFontFile(draft, 'Club Serif', new File(['x'], 'bold.woff2'), objectUrl, {
      weight: '700',
    });
    draft = addFontFile(draft, 'Club Sans', new File(['x'], 'sans.TTF'), objectUrl);
    expect(draft.design.fonts).toEqual([
      {
        family: 'Club Serif',
        files: [
          { file: 'fonts/club-serif.woff2', weight: '400 700', style: 'normal' },
          { file: 'fonts/club-serif-2.woff2', weight: '700' },
        ],
      },
      { family: 'Club Sans', files: [{ file: 'fonts/club-sans-1.ttf' }] },
    ]);
    expect(fileUrl(draft, 'fonts/club-sans-1.ttf')).toBe('blob:http://localhost/2');
  });

  it('takes no file that is neither an image nor a font', () => {
    const draft = draftFrom(clubFrame(), 'Club');
    const text = new File(['x'], 'notes.txt', { type: 'text/plain' });
    expect(addFontFile(draft, 'Club Sans', text, objectUrls())).toBe(draft);
    expect(setBackground(draft, text, objectUrls())).toBe(draft);
    expect(addFontFile(draft, 'Club Sans', png(), objectUrls())).toBe(draft);
  });

  it('removes a font file, and the family with its last', () => {
    let draft = addFontFile(
      draftFrom(clubFrame(), 'Club'),
      'Club Serif',
      new File(['x'], 'b.woff2'),
      objectUrls(),
    );
    draft = removeFontFile(draft, 'Club Serif', 0);
    expect(draft.design.fonts[0].files.map((file) => file.file)).toEqual([
      'fonts/club-serif-2.woff2',
    ]);
    draft = removeFontFile(draft, 'Club Serif', 0);
    expect(draft.design.fonts).toEqual([]);
    expect(removeFont(draftFrom(clubFrame(), 'Club'), 'Club Serif').design.fonts).toEqual([]);
  });

  it('shows the draft as a detail: saved files at their addresses, new ones at blob:', () => {
    const draft = setBackground(draftFrom(clubFrame(), 'Club'), png(), objectUrls());
    const detail = draftDetail(draft);
    expect(detail.id).toBe('draft');
    expect(detail.name).toBe('Club');
    expect(detail.design).toBe(draft.design);
    expect(detail.files['images/background.png']).toBe('blob:http://localhost/1');
    expect(detail.files['images/club.svg']).toBe(fileAddress('images/club.svg'));
  });

  it('owns the blob: addresses of the files chosen and lets go of those no longer named', () => {
    const objectUrl = objectUrls();
    let draft = setBackground(draftFrom(clubFrame(), 'Club'), png(), objectUrl);
    draft = setBackground(draft, svg(), objectUrl);
    draft = setFieldImage(draft, 2, png(), objectUrl);
    expect(draftUrls(draft)).toEqual([
      'blob:http://localhost/1',
      'blob:http://localhost/2',
      'blob:http://localhost/3',
    ]);
    const tidied = tidyFiles(draft);
    // The first background is replaced: its address is let go.
    expect(tidied.released).toEqual(['blob:http://localhost/1']);
    expect(Object.keys(tidied.draft.added)).toEqual(['images/background.svg', 'images/image.png']);
    expect(draftUrls(tidied.draft)).toEqual(['blob:http://localhost/2', 'blob:http://localhost/3']);
    // Removing the field lets go of its image.
    const without = tidyFiles({
      ...tidied.draft,
      design: removeField(tidied.draft.design, 2),
    });
    expect(without.released).toEqual(['blob:http://localhost/3']);
    // Nothing to let go: the same draft.
    expect(tidyFiles(without.draft).draft).toBe(without.draft);
  });
});

describe('fields', () => {
  it('knows every kind, texts first', () => {
    expect(fieldKinds).toEqual([
      'text',
      'place',
      'name',
      'drivers',
      'car',
      'run',
      'event',
      'location',
      'date',
      'signature',
      'values',
      'logo',
      'driver_photo',
      'car_image',
      'image',
      'line',
      'box',
    ]);
  });

  it('adds a field with the defaults of its kind, in the middle of the page', () => {
    const name = newField('name', 'portrait');
    expect(name).toEqual({
      kind: 'name',
      x: 15,
      y: 138.5,
      width: 180,
      height: 20,
      rotate: 0,
      font: { family: 'Inter', weight: 400, style: 'normal' },
      size: 28,
      min_size: 14,
      wrap_size: 14,
      color: '#000000',
      align: 'center',
      valign: 'middle',
      line_height: 1.15,
      letter_spacing: 0,
      balance_spacing: true,
      uppercase: false,
    });
    expect(newField('text', 'landscape', { text: 'Well done' })).toMatchObject({
      text: 'Well done',
      x: 58.5,
      width: 180,
    });
    expect(newField('values', 'portrait')).toMatchObject({
      layout: 'row',
      label_size: 7,
      label_color: '#000000',
      size: 14,
      min_size: 7,
    });
    expect(newField('signature', 'portrait')).toMatchObject({
      text: '{signature}',
      line_color: '#000000',
      line_width: 0.3,
    });
    expect(newField('logo', 'portrait')).toEqual({
      kind: 'logo',
      x: 80,
      y: 133.5,
      width: 50,
      height: 30,
      rotate: 0,
      fit: 'contain',
      align: 'center',
      valign: 'middle',
    });
    expect(newField('line', 'portrait')).toEqual({
      kind: 'line',
      x: 20,
      y: 148,
      width: 170,
      height: 1,
      rotate: 0,
      color: '#000000',
      thickness: 0.3,
    });
    expect(newField('box', 'portrait')).toMatchObject({
      kind: 'box',
      color: '#000000',
      border_width: 0,
      border_style: 'solid',
      radius: 0,
      skew: 0,
    });
    expect(newField('place', 'portrait')).toMatchObject({
      scale_by_digits: false,
      suffix: { scale: 1, color: '#000000', gap: 0 },
    });
    expect(newField('image', 'portrait', { file: 'images/x.png' })).toMatchObject({
      file: 'images/x.png',
      fit: 'contain',
    });
    for (const kind of fieldKinds) {
      const field = newField(kind, 'portrait');
      expect(field.kind).toBe(kind);
      expect(field.x + field.width).toBeLessThanOrEqual(210);
      expect((field.y ?? 0) + field.height).toBeLessThanOrEqual(297);
    }
  });

  it('adds fields on top, up to 60', () => {
    let design = clubFrame().design;
    design = addField(design, newField('date', 'landscape'));
    expect(design.fields.at(-1)?.kind).toBe('date');
    while (canAddField(design)) design = addField(design, newField('car', 'landscape'));
    expect(design.fields).toHaveLength(MAX_FIELDS);
    expect(addField(design, newField('car', 'landscape'))).toBe(design);
  });

  it('moves a field up and down the order, and removes it', () => {
    const draft = draftFrom(clubFrame(), 'Club');
    const kinds = (design: CertificateLayout) => design.fields.map((field) => field.kind);
    expect(kinds(moveField(draft.design, 0, 2))).toEqual(['name', 'image', 'text']);
    expect(kinds(moveField(draft.design, 2, 0))).toEqual(['image', 'text', 'name']);
    expect(moveField(draft.design, 0, 5)).toBe(draft.design);
    expect(kinds(removeField(draft.design, 1))).toEqual(['text', 'image']);
    expect(kinds(draft.design)).toEqual(['text', 'name', 'image']);
  });

  it('replaces a field', () => {
    const design = clubFrame().design;
    const moved = { ...design.fields[1], x: 5 } as CertificateField;
    expect(replaceField(design, 1, moved).fields[1]).toBe(moved);
    expect(design.fields[1].x).toBe(30);
  });

  it('changes a field’s kind where it is, keeping how its text looks', () => {
    const name = clubFrame().design.fields[1];
    const place = withKind(name, 'place');
    expect(place).toMatchObject({ kind: 'place', x: 30, y: 85, width: 237, height: 20 });
    expect(place).toMatchObject(textStyle);
    expect(withKind(name, 'values')).toMatchObject({
      ...textStyle,
      layout: 'row',
      label_size: 10,
      label_color: '#000000',
    });
    const logo = withKind(name, 'logo');
    expect(logo).toEqual({
      kind: 'logo',
      x: 30,
      y: 85,
      width: 237,
      height: 20,
      rotate: 0,
      fit: 'contain',
      align: 'center',
      valign: 'middle',
    });
    // Where it follows another, it keeps following it.
    const following = { ...name, y: undefined, follows: { field: 'top', gap: 2 } };
    expect(withKind(following as CertificateField, 'car')).toMatchObject({
      kind: 'car',
      follows: { field: 'top', gap: 2 },
    });
    expect(withKind(following as CertificateField, 'car')).not.toHaveProperty('y');
    expect(withKind(logo, 'text', { text: 'Hello' })).toMatchObject({
      kind: 'text',
      text: 'Hello',
      size: 16,
    });
  });
});

describe('a field following another', () => {
  const name = clubFrame().design.fields[1];
  const following = {
    ...name,
    y: undefined,
    follows: { field: 'top', gap: 2 },
  } as unknown as CertificateField;

  it('moves by its gap, and a field at its y by its y', () => {
    const moved = framed(following, { x: 40, y: 103, width: 100, height: 10 }, 100);
    expect(moved).toMatchObject({
      x: 40,
      width: 100,
      height: 10,
      follows: { field: 'top', gap: 5 },
    });
    expect(moved).not.toHaveProperty('y');
    expect(framed(name, { x: 40, y: 103, width: 100, height: 10 }, 85)).toMatchObject({ y: 103 });
  });

  it('has its gap in the form', () => {
    expect(fieldValue(following, 'gap')).toBe(2);
    expect(withFieldValue(following, 'gap', 4)).toMatchObject({
      follows: { field: 'top', gap: 4 },
    });
    expect(withFieldValue(name, 'gap', 4)).toBe(name);
    expect(fieldValue(name, 'gap')).toBeNull();
  });

  it('keeps following on a page of another side', () => {
    const design = { ...clubFrame().design, fields: [following] };
    const turned = withPage(design, 'portrait').fields[0];
    expect(turned).not.toHaveProperty('y');
    expect(turned.follows).toEqual({ field: 'top', gap: 2 });
  });
});

describe('the geometry of a field', () => {
  const frame: Frame = { x: 20, y: 30, width: 50, height: 20 };

  it('turns pixels into mm and back at a scale', () => {
    expect(pxToMm(150, 3)).toBe(50);
    expect(mmToPx(50, 3)).toBe(150);
  });

  it('moves on the 1 mm grid, freely to a tenth, and stays on the page', () => {
    expect(moveFrame(frame, 10.4, -5.6, 'portrait')).toEqual({ ...frame, x: 30, y: 24 });
    expect(moveFrame(frame, 10.44, -5.66, 'portrait', true)).toEqual({
      ...frame,
      x: 30.4,
      y: 24.3,
    });
    expect(moveFrame(frame, -100, 1000, 'portrait')).toEqual({ ...frame, x: 0, y: 277 });
    expect(moveFrame({ ...frame, width: 12.5 }, 500, 0, 'portrait').x).toBe(197.5);
  });

  it('resizes at each of eight handles', () => {
    expect(HANDLES).toEqual(['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w']);
    const at = (handle: (typeof HANDLES)[number]) => resizeFrame(frame, handle, 5, 5, 'portrait');
    expect(at('se')).toEqual({ x: 20, y: 30, width: 55, height: 25 });
    expect(at('nw')).toEqual({ x: 25, y: 35, width: 45, height: 15 });
    expect(at('n')).toEqual({ x: 20, y: 35, width: 50, height: 15 });
    expect(at('e')).toEqual({ x: 20, y: 30, width: 55, height: 20 });
    expect(at('s')).toEqual({ x: 20, y: 30, width: 50, height: 25 });
    expect(at('w')).toEqual({ x: 25, y: 30, width: 45, height: 20 });
    expect(at('ne')).toEqual({ x: 20, y: 35, width: 55, height: 15 });
    expect(at('sw')).toEqual({ x: 25, y: 30, width: 45, height: 25 });
  });

  it('keeps a resized field at least 1 mm and on the page', () => {
    expect(resizeFrame(frame, 'e', -100, 0, 'portrait')).toEqual({ ...frame, width: 1 });
    expect(resizeFrame(frame, 'w', 100, 0, 'portrait')).toEqual({ ...frame, x: 69, width: 1 });
    expect(resizeFrame(frame, 'nw', -100, -100, 'portrait')).toEqual({
      x: 0,
      y: 0,
      width: 70,
      height: 50,
    });
    expect(resizeFrame(frame, 'se', 1000, 1000, 'portrait')).toEqual({
      x: 20,
      y: 30,
      width: 190,
      height: 267,
    });
    expect(resizeFrame(frame, 'se', 2.26, 0, 'portrait', true).width).toBe(52.3);
  });

  it('drags by pixels at a scale', () => {
    expect(dragFrame(frame, 'move', 30, 15, 3, 'portrait', false)).toEqual({
      ...frame,
      x: 30,
      y: 35,
    });
    expect(dragFrame(frame, 'se', 30, 15, 3, 'portrait', false)).toEqual({
      ...frame,
      width: 60,
      height: 25,
    });
  });

  it('moves by 1 mm with the arrow keys, 10 mm with Shift, and stays on the page', () => {
    expect(nudgeFrame(frame, 'ArrowLeft', false, 'portrait')).toEqual({ ...frame, x: 19 });
    expect(nudgeFrame(frame, 'ArrowDown', true, 'portrait')).toEqual({ ...frame, y: 40 });
    expect(nudgeFrame({ ...frame, x: 12.5 }, 'ArrowRight', false, 'portrait')?.x).toBe(13.5);
    expect(nudgeFrame({ ...frame, y: 3 }, 'ArrowUp', true, 'portrait')?.y).toBe(0);
    expect(nudgeFrame(frame, 'Enter', false, 'portrait')).toBeNull();
  });

  it('keeps the fields on the page when it turns', () => {
    const design = withPage(clubFrame().design, 'portrait');
    expect(design.page).toBe('portrait');
    // 257 mm wide on a 210 mm page: as wide as the page, at its left.
    expect(design.fields[0]).toMatchObject({ x: 0, width: 210 });
    expect(design.fields[1]).toMatchObject({ x: 0, width: 210, y: 85 });
    expect(design.fields[2]).toMatchObject({ x: 120, y: 170 });
    const back = withPage(design, 'landscape');
    expect(back.fields[1]).toMatchObject({ x: 0, width: 210, y: 85 });
    const low = { ...design.fields[2], y: 280, height: 15 } as CertificateField;
    expect(withPage(replaceField(design, 2, low), 'landscape').fields[2]).toMatchObject({
      y: 195,
      height: 15,
    });
  });
});

describe('hits and handles on the page', () => {
  const frame: Frame = { x: 20, y: 30, width: 50, height: 20 };

  it('puts the handles at the corners and the middles of the edges', () => {
    expect(HANDLES.map((handle) => handlePoint(frame, handle))).toEqual([
      { x: 20, y: 30 },
      { x: 45, y: 30 },
      { x: 70, y: 30 },
      { x: 70, y: 40 },
      { x: 70, y: 50 },
      { x: 45, y: 50 },
      { x: 20, y: 50 },
      { x: 20, y: 40 },
    ]);
  });

  it('finds the handle within reach, the nearest, also outside the field', () => {
    expect(handleAt(frame, { x: 21, y: 31 }, 2)).toBe('nw');
    expect(handleAt(frame, { x: 18.5, y: 51.5 }, 2)).toBe('sw');
    expect(handleAt(frame, { x: 46, y: 29 }, 2)).toBe('n');
    expect(handleAt(frame, { x: 71.9, y: 40 }, 2)).toBe('e');
    expect(handleAt(frame, { x: 70, y: 52.1 }, 2)).toBeNull();
    expect(handleAt(frame, { x: 40, y: 40 }, 2)).toBeNull();
    // A wider reach, as for a finger.
    expect(handleAt(frame, { x: 70, y: 54 }, 5)).toBe('se');
  });

  it('leaves the inside of a small field to moving it', () => {
    const small: Frame = { x: 10, y: 10, width: 2, height: 2 };
    expect(handleAt(small, { x: 11, y: 11 }, 3)).toBeNull();
    expect(handleAt(small, { x: 10.2, y: 10.1 }, 3)).toBe('nw');
    expect(handleAt(small, { x: 13, y: 11 }, 3)).toBe('e');
  });

  it('finds the field drawn last at a point, edges included', () => {
    const fields: Frame[] = [
      { x: 0, y: 0, width: 210, height: 297 },
      frame,
      { x: 60, y: 45, width: 20, height: 10 },
    ];
    expect(fieldAt(fields, { x: 30, y: 35 })).toBe(1);
    expect(fieldAt(fields, { x: 65, y: 48 })).toBe(2);
    expect(fieldAt(fields, { x: 70, y: 50 })).toBe(2);
    expect(fieldAt(fields, { x: 5, y: 5 })).toBe(0);
    expect(fieldAt(fields.slice(1), { x: 5, y: 5 })).toBeNull();
    expect(fieldAt([], { x: 5, y: 5 })).toBeNull();
  });

  it('picks a handle of the selected field first, else the field to move', () => {
    const fields: Frame[] = [frame, { x: 60, y: 45, width: 20, height: 10 }];
    // The selected field's corner, though another field lies on it.
    expect(pickAt(fields, 0, { x: 70, y: 50 }, 2)).toEqual({ index: 0, handle: 'se' });
    expect(pickAt(fields, 1, { x: 70, y: 50 }, 2)).toEqual({ index: 1, handle: 'move' });
    expect(pickAt(fields, null, { x: 70, y: 50 }, 2)).toEqual({ index: 1, handle: 'move' });
    expect(pickAt(fields, 0, { x: 30, y: 40 }, 2)).toEqual({ index: 0, handle: 'move' });
    expect(pickAt(fields, 0, { x: 150, y: 150 }, 2)).toBeNull();
    // A selection that is gone counts as none.
    expect(pickAt(fields, 5, { x: 30, y: 40 }, 2)).toEqual({ index: 0, handle: 'move' });
  });

  it('shows the way a handle resizes as the cursor', () => {
    expect(HANDLES.map(handleCursor)).toEqual([
      'nwse-resize',
      'ns-resize',
      'nesw-resize',
      'ew-resize',
      'nwse-resize',
      'ns-resize',
      'nesw-resize',
      'ew-resize',
    ]);
  });

  it('names a field and where it is, in the language', () => {
    const name = { ...frame, x: 20.5, kind: 'name' } as CertificateField;
    expect(frameLabel(name, t, 'en')).toBe('Name: left 20.5 mm, top 30 mm, 50 × 20 mm');
    expect(frameLabel(name, tIn('de'), 'de')).toBe('Name: links 20,5 mm, oben 30 mm, 50 × 20 mm');
    const text = { ...frame, kind: 'text', text: '  Certificate\nof merit ' } as CertificateField;
    expect(frameLabel(text, t, 'en')).toBe(
      'Text “Certificate of merit”: left 20 mm, top 30 mm, 50 × 20 mm',
    );
    const long = { ...text, text: 'x'.repeat(60) } as CertificateField;
    expect(frameLabel(long, t, 'en')).toContain(`“${'x'.repeat(40)}…”`);
  });
});

describe('sample data', () => {
  it('shows a race with the values printed for a race', () => {
    const sample = sampleCertificate({ kind: 'race', team: false, longName: false }, 'en', t);
    expect(sample.certificate).toMatchObject({ place: 1, team: false, drivers: [] });
    expect(sample.certificate.stats.map((stat) => stat.id)).toEqual([
      'laps',
      'time',
      'best',
      'lane',
    ]);
    expect(sample.certificate.car).toContain('1:32');
    expect(sample.subtitle).toBe('Race');
    expect(sample.texts.signature).toBe('Race control');
    expect(sample.texts.event).not.toBe('');
    expect(sample.texts.location).not.toBe('');
    expect(sample.texts.date).not.toBe('');
    expect(sample.photo).toMatch(/^data:image\/svg\+xml,/);
    expect(sample.carImage).toMatch(/^data:image\/svg\+xml,/);
  });

  it('shows a team with its drivers and no driver’s photo', () => {
    const sample = sampleCertificate(
      { kind: 'race', team: true, longName: false },
      'de',
      tIn('de'),
    );
    expect(sample.certificate.team).toBe(true);
    expect(sample.certificate.drivers.length).toBeGreaterThan(1);
    expect(sample.photo).toBeNull();
    expect(sample.subtitle).toBe('Rennen');
    expect(sample.certificate.stats.find((stat) => stat.id === 'best')?.value).toContain(',');
  });

  it('shows a series and an evening with their values', () => {
    const series = sampleCertificate({ kind: 'series', team: false, longName: false }, 'en', t);
    expect(series.certificate.stats.map((stat) => stat.id)).toEqual(['points', 'wins', 'rounds']);
    expect(series.carImage).toBeNull();
    const evening = sampleCertificate({ kind: 'evening', team: false, longName: false }, 'en', t);
    expect(evening.certificate.stats.map((stat) => stat.id)).toEqual(['pole', 'fastest']);
    expect(new Set([series.texts.event, evening.texts.event]).size).toBe(2);
  });

  it('has a long name to see a text made smaller', () => {
    const short = sampleCertificate({ kind: 'race', team: false, longName: false }, 'en', t);
    const long = sampleCertificate({ kind: 'race', team: false, longName: true }, 'en', t);
    expect(long.certificate.name.length).toBeGreaterThan(2 * short.certificate.name.length);
    const team = sampleCertificate({ kind: 'evening', team: true, longName: true }, 'en', t);
    expect(team.certificate.team).toBe(true);
    expect(team.certificate.name.length).toBeGreaterThan(30);
  });
});

describe('saving', () => {
  /** A draft of club-frame with a new background, a new font and a field
   * of an image left out again. */
  function changed(): CertificateDraft {
    const objectUrl = objectUrls();
    let draft = setBackground(draftFrom(clubFrame(), 'Club'), png(), objectUrl);
    draft = addFontFile(draft, 'Club Sans', new File(['x'], 'sans.woff2'), objectUrl);
    draft = setFieldImage(draft, 2, png(), objectUrl);
    return { ...draft, design: removeField(draft.design, 2) };
  }

  it('puts only the new files the design names', () => {
    expect(fileSteps(changed()).map((step) => step.path)).toEqual([
      'images/background.png',
      'fonts/club-sans-1.woff2',
    ]);
  });

  it('creates a copy, then puts its files, then its design', async () => {
    const { api, calls } = fakeApi();
    const created = vi.fn();
    const saved = await saveDesign(
      api,
      { editing: null, copyOf: 'club-frame' },
      changed(),
      created,
    );
    expect(calls).toEqual([
      'create Club club-frame',
      'put club-frame-2 images/background.png',
      'put club-frame-2 fonts/club-sans-1.woff2',
      'update club-frame-2 Club',
    ]);
    expect(created).toHaveBeenCalledWith('club-frame-2', expect.objectContaining({ name: 'Club' }));
    expect(saved.id).toBe('club-frame-2');
    const change = api.updateCertificateDesign.mock.calls[0][1];
    expect(change.design.background).toEqual({ file: 'images/background.png' });
    expect(change.design.fields).toHaveLength(2);
  });

  it('creates a new one without a copy', async () => {
    const { api, calls } = fakeApi();
    await saveDesign(api, { editing: null, copyOf: null }, starterDraft('Club', t));
    expect(calls).toEqual(['create Club -', 'update club-frame-2 Club']);
  });

  it('changes one of one’s own in place', async () => {
    const { api, calls } = fakeApi();
    await saveDesign(api, { editing: 'club-frame', copyOf: null }, changed());
    expect(calls).toEqual([
      'put club-frame images/background.png',
      'put club-frame fonts/club-sans-1.woff2',
      'update club-frame Club',
    ]);
  });

  it('deletes the files it put when the design is refused, and throws', async () => {
    const { api, calls } = fakeApi();
    api.updateCertificateDesign.mockRejectedValueOnce(
      invalid({ reason: 'bad_value', field: 'design.fields[0].x' }),
    );
    await expect(
      saveDesign(api, { editing: 'club-frame', copyOf: null }, changed()),
    ).rejects.toThrow('certificate_design_invalid');
    expect(calls).toEqual([
      'put club-frame images/background.png',
      'put club-frame fonts/club-sans-1.woff2',
      'delete club-frame images/background.png',
      'delete club-frame fonts/club-sans-1.woff2',
    ]);
  });

  it('stops at a refused file and deletes those put before it', async () => {
    const { api, calls } = fakeApi();
    api.putCertificateFile
      .mockImplementationOnce(async (id: string, path: string) => {
        calls.push(`put ${id} ${path}`);
        return clubFrame();
      })
      .mockRejectedValueOnce(
        invalid({ reason: 'wrong_file_kind', file: 'fonts/club-sans-1.woff2' }),
      );
    const created = vi.fn();
    await expect(
      saveDesign(api, { editing: null, copyOf: null }, changed(), created),
    ).rejects.toThrow('certificate_design_invalid');
    expect(calls).toEqual([
      'create Club -',
      'put club-frame-2 images/background.png',
      'delete club-frame-2 images/background.png',
    ]);
    // The design exists now: saving again changes it.
    expect(created).toHaveBeenCalledWith('club-frame-2', expect.objectContaining({ name: 'Club' }));
  });

  it('throws the refusal even when deleting a file fails too', async () => {
    const { api } = fakeApi();
    const refusal = invalid({ reason: 'bad_value', field: 'name' });
    api.updateCertificateDesign.mockRejectedValueOnce(refusal);
    api.deleteCertificateFile.mockRejectedValue(new ApiError('network'));
    await expect(saveDesign(api, { editing: 'club-frame', copyOf: null }, changed())).rejects.toBe(
      refusal,
    );
    expect(api.deleteCertificateFile).toHaveBeenCalledTimes(2);
  });
});

describe('checks before saving', () => {
  it('finds none in a design read or started', () => {
    expect(draftProblems(draftFrom(clubFrame(), 'Club frame'))).toEqual([]);
    expect(draftProblems(starterDraft('Club', t))).toEqual([]);
  });

  it('wants a name of 1 to 60 characters, not blank, without control characters', () => {
    const named = (name: string) => draftProblems(draftFrom(clubFrame(), name));
    expect(named(' ')).toEqual([{ place: { area: 'name' }, reason: 'bad_value' }]);
    expect(named('x'.repeat(61))).toHaveLength(1);
    expect(named('Club\tframe')).toHaveLength(1);
    expect(named('x'.repeat(60))).toEqual([]);
  });

  it('finds what the service would refuse, at its place', () => {
    const draft = draftFrom(clubFrame(), 'Club');
    draft.design.paper = 'white';
    draft.design.fields = [...draft.design.fields, newField('image', 'landscape')];
    expect(draftProblems(draft)).toEqual([
      { place: { area: 'design', key: 'paper' }, reason: 'bad_color' },
      { place: { area: 'field', index: 3, key: 'file' }, reason: 'bad_path' },
    ]);
  });
});

describe('where a refusal is', () => {
  const draft = () => draftFrom(clubFrame(), 'Club');

  it('finds the field the service names', () => {
    const at = (field: string) =>
      refusalPlace(invalid({ reason: 'bad_value', field }), draft(), t)?.place;
    expect(at('name')).toEqual({ area: 'name' });
    expect(at('design.page')).toEqual({ area: 'design', key: 'page' });
    expect(at('design.paper')).toEqual({ area: 'design', key: 'paper' });
    expect(at('design.background.file')).toEqual({ area: 'design', key: 'background' });
    expect(at('design.logo')).toEqual({ area: 'design', key: 'logo' });
    expect(at('design.fonts[0].files[1].weight')).toEqual({ area: 'font', index: 0 });
    expect(at('design.fields[2].x')).toEqual({ area: 'field', index: 2, key: 'x' });
    expect(at('design.fields[1].font.family')).toEqual({ area: 'field', index: 1, key: 'font' });
    expect(at('design.fields[1]')).toEqual({ area: 'field', index: 1, key: null });
    expect(at('design.fields')).toEqual({ area: 'design', key: 'fields' });
    // The manifest's names, as the rules in the browser give them.
    expect(at('certificate.fields[0].size')).toEqual({ area: 'field', index: 0, key: 'size' });
    expect(at('elsewhere')).toBeUndefined();
  });

  it('finds the place of a file refused by its path', () => {
    const at = (file: string) =>
      refusalPlace(invalid({ reason: 'type_mismatch', file }), draft(), t);
    expect(at('images/frame.svg')?.place).toEqual({ area: 'design', key: 'background' });
    expect(at('images/club.svg')?.place).toEqual({ area: 'design', key: 'logo' });
    expect(at('fonts/club-serif.woff2')?.place).toEqual({ area: 'font', index: 0 });
    expect(at('images/sponsor.png')?.place).toEqual({ area: 'field', index: 2, key: 'file' });
    expect(at('images/unknown.png')).toBeNull();
  });

  it('says the reason, or the code’s text for a reason it does not know', () => {
    const known = refusalPlace(invalid({ reason: 'bad_color', field: 'design.paper' }), draft(), t);
    expect(known?.text).toBe('A colour is not in hex (#rgb, #rrggbb or #rrggbbaa).');
    expect(
      refusalPlace(invalid({ reason: 'bad_color', field: 'design.paper' }), draft(), tIn('de'))
        ?.text,
    ).toBe(translate('de', 'extensions.reason.bad_color'));
    const unknown = refusalPlace(invalid({ reason: 'new', field: 'name' }), draft(), t);
    expect(unknown?.text).toBe(t('api_error.certificate_design_invalid'));
  });

  it('has no place for other refusals', () => {
    expect(refusalPlace(new ApiError('unknown_certificate_design'), draft(), t)).toBeNull();
    expect(refusalPlace(new Error('x'), draft(), t)).toBeNull();
    expect(refusalPlace(invalid({ reason: 'bad_value' }), draft(), t)).toBeNull();
  });
});

describe('the editor’s form', () => {
  const draft = () => draftFrom(clubFrame(), 'Club');
  const keysOf = (field: CertificateField, page: 'portrait' | 'landscape' = 'landscape') =>
    fieldForm(field, page, ['Club Serif'], t).map((group) => [
      group.key,
      group.fields.map((each) => each.key),
    ]);

  it('names a copy and a field', () => {
    expect(copyName(t, 'Club frame')).toBe('Club frame (copy)');
    expect(copyName(tIn('de'), 'Club frame')).toBe('Club frame (Kopie)');
    const [text, name] = clubFrame().design.fields;
    expect(fieldName(name, t)).toBe('Name');
    expect(fieldName(text, t)).toBe('Text “Certificate”');
    expect(fieldName({ ...text, text: 'y'.repeat(50) } as CertificateField, t)).toContain(
      `“${'y'.repeat(40)}…”`,
    );
  });

  it('adds a text field with a text in the UI’s language', () => {
    expect(editorField('text', 'portrait', t)).toMatchObject({ kind: 'text', text: 'Your text' });
    expect(editorField('text', 'portrait', tIn('de'))).toMatchObject({ text: 'Ihr Text' });
    expect(editorField('car', 'portrait', t)).toEqual(newField('car', 'portrait'));
  });

  it('adds an image field with the image chosen, on top', () => {
    const urls = objectUrls();
    const image = new File(['png'], 'Sponsor Logo.png', { type: 'image/png' });
    const next = addImageField(draft(), image, urls);
    expect(next.design.fields).toHaveLength(4);
    expect(next.design.fields[3]).toMatchObject({ kind: 'image', file: 'images/sponsor-logo.png' });
    expect(next.added['images/sponsor-logo.png']).toEqual({
      file: image,
      url: 'blob:http://localhost/1',
    });
    const text = new File(['x'], 'notes.txt', { type: 'text/plain' });
    const same = draft();
    expect(addImageField(same, text, urls)).toBe(same);
    let full = draft();
    while (canAddField(full.design)) {
      full = { ...full, design: addField(full.design, newField('car', 'landscape')) };
    }
    expect(addImageField(full, image, urls)).toBe(full);
  });

  it('describes the values of each kind of field', () => {
    const [text, name, image] = clubFrame().design.fields;
    const look = [
      'family',
      'weight',
      'style',
      'size',
      'min_size',
      'wrap_size',
      'color',
      'align',
      'valign',
      'line_height',
      'letter_spacing',
      'balance_spacing',
      'uppercase',
    ];
    const frame = ['frame', ['x', 'y', 'width', 'height', 'rotate']];
    const box = [
      'border_color',
      'border_width',
      'border_style',
      'radius',
      'skew',
      'padding_x',
      'padding_y',
    ];
    expect(keysOf(text)).toEqual([
      frame,
      ['text', ['text', ...look]],
      ['shadow', ['shadow.x', 'shadow.y', 'shadow.color']],
      ['box', ['box.fill', ...box.map((key) => `box.${key}`)]],
    ]);
    expect(keysOf(name)[1]).toEqual(['text', look]);
    expect(keysOf(newField('place', 'landscape'))[1]).toEqual([
      'text',
      [...look, 'scale_by_digits'],
    ]);
    expect(keysOf(newField('values', 'landscape'))[4]).toEqual([
      'values',
      [
        'layout',
        'label_size',
        'label_color',
        'label_letter_spacing',
        'label_uppercase',
        'label_gap',
        'rule_color',
        'rule_width',
        'divider_width',
        'padding',
        'label_above',
        'cell_gap',
        'icon_size',
      ],
    ]);
    expect(keysOf(newField('values', 'landscape'))[5]).toEqual([
      'cell',
      ['cell.fill', ...box.map((key) => `cell.${key}`)],
    ]);
    expect(keysOf(newField('signature', 'landscape'))[1]).toEqual(['text', ['text', ...look]]);
    expect(keysOf(newField('signature', 'landscape'))[4]).toEqual([
      'line',
      ['line_color', 'line_width'],
    ]);
    expect(keysOf(image)).toEqual([
      frame,
      ['image', ['file', 'fit', 'align', 'valign']],
      ['frame_box', ['box.fill', ...box.map((key) => `box.${key}`)]],
    ]);
    expect(keysOf(newField('logo', 'landscape'))[1]).toEqual(['image', ['fit', 'align', 'valign']]);
    expect(keysOf(newField('line', 'landscape'))[1]).toEqual(['shape', ['color', 'thickness']]);
    expect(keysOf(newField('box', 'landscape'))[1]).toEqual([
      'shape',
      ['color', ...box.slice(0, 5)],
    ]);
    // A field that follows another shows its gap instead of its y.
    const following = { ...name, y: undefined, follows: { gap: 2 } } as CertificateField;
    expect(keysOf(following)[0]).toEqual(['frame', ['x', 'gap', 'width', 'height', 'rotate']]);
  });

  it('keeps the frame on the page and the sizes within the rules', () => {
    const [text] = clubFrame().design.fields;
    const fields = (page: 'portrait' | 'landscape') =>
      Object.fromEntries(
        fieldForm(text, page, [], t)
          .flatMap((group) => group.fields)
          .map((each) => [each.key, each]),
      );
    expect(fields('landscape').x).toMatchObject({ type: 'number', min: 0, max: 296, step: 0.1 });
    expect(fields('portrait').x).toMatchObject({ max: 209 });
    expect(fields('portrait').height).toMatchObject({ min: 1, max: 297, step: 0.1 });
    expect(fields('portrait').size).toMatchObject({ min: 4, max: 400, step: 0.01, required: true });
    expect(fields('portrait').weight).toMatchObject({ min: 1, max: 1000, step: 1 });
    expect(fields('portrait').text).toMatchObject({
      type: 'text',
      max_length: 500,
      required: true,
    });
    expect(fields('portrait').x.label).toBe('From the left');
  });

  it('offers the design’s own fonts, the bundled and the generic ones', () => {
    const [text] = clubFrame().design.fields;
    const family = (families: string[], field = text) =>
      fieldForm(field, 'landscape', families, t)[1].fields.find((each) => each.key === 'family');
    const options = (family(['Club Serif']) as { options: { value: string; label: string }[] })
      .options;
    expect(options[0]).toEqual({ value: 'Club Serif', label: 'Club Serif (own font)' });
    expect(options.map((option) => option.value)).toEqual(
      expect.arrayContaining(['Inter', 'Noto Serif Display', 'serif', 'sans-serif']),
    );
    // A family no longer there still shows, so the problem can be seen.
    const gone = { ...text, font: { ...textStyle.font, family: 'Gone' } } as CertificateField;
    const kept = (family([], gone) as { options: { value: string }[] }).options;
    expect(kept.map((option) => option.value)).toContain('Gone');
  });

  it('reads and changes a field’s values by the form’s keys', () => {
    const [text, , image] = clubFrame().design.fields;
    expect(fieldValue(text, 'x')).toBe(20);
    expect(fieldValue(text, 'family')).toBe('Inter');
    expect(fieldValue(text, 'weight')).toBe(400);
    expect(fieldValue(text, 'style')).toBe('normal');
    expect(fieldValue(text, 'text')).toBe('Certificate');
    expect(fieldValue(image, 'file')).toBe('images/sponsor.png');
    expect(fieldValue(image, 'size')).toBeNull();

    expect(withFieldValue(text, 'width', 100)).toMatchObject({ width: 100, x: 20 });
    expect(withFieldValue(text, 'family', 'Club Serif')).toMatchObject({
      font: { family: 'Club Serif', weight: 400, style: 'normal' },
    });
    expect(withFieldValue(text, 'weight', 700)).toMatchObject({ font: { weight: 700 } });
    expect(withFieldValue(text, 'style', 'italic')).toMatchObject({ font: { style: 'italic' } });
    expect(withFieldValue(text, 'align', 'left')).toMatchObject({ align: 'left' });
    // Values the kind has not are left alone.
    expect(withFieldValue(image, 'size', 12)).toBe(image);
    const name = clubFrame().design.fields[1];
    expect(withFieldValue(name, 'text', 'x')).toBe(name);
    expect(text.x).toBe(20);
  });

  it('sets a value of a shadow or a box, and leaves out what is emptied', () => {
    const [text, , image] = clubFrame().design.fields;
    expect(fieldValue(text, 'shadow.x')).toBeNull();
    const shaded = withFieldValue(text, 'shadow.x', 0.7);
    expect(shaded).toMatchObject({ shadow: { x: 0.7 } });
    expect(fieldValue(shaded, 'shadow.x')).toBe(0.7);
    const coloured = withFieldValue(shaded, 'shadow.color', '#22305a');
    expect(coloured).toMatchObject({ shadow: { x: 0.7, color: '#22305a' } });
    expect(withFieldValue(coloured, 'shadow.x', null)).toMatchObject({
      shadow: { color: '#22305a' },
    });
    // Without anything left, the shadow is gone.
    expect('shadow' in withFieldValue(shaded, 'shadow.x', null)).toBe(false);
    expect(withFieldValue(image, 'box.radius', 4)).toMatchObject({ box: { radius: 4 } });
    expect(withFieldValue(image, 'box.fill', '')).toEqual(image);
    // A kind without a box keeps none.
    const line = newField('line', 'landscape');
    expect(withFieldValue(line, 'box.radius', 4)).toBe(line);
    expect(withFieldValue(text, 'rotate', 5)).toMatchObject({ rotate: 5 });
  });

  it('shows a problem of a field’s font at its family', () => {
    expect(formKeyOf('box.radius')).toBe('box.radius');
    expect(fieldPlace('certificate.fields[2].box.radius')).toEqual({
      area: 'field',
      index: 2,
      key: 'box.radius',
    });
    expect(formKeyOf('font')).toBe('family');
    expect(formKeyOf('x')).toBe('x');
    expect(formKeyOf(null)).toBeNull();
  });

  it('changes the weight and style of a font file of its own', () => {
    const changed = setFontFile(draft(), 'Club Serif', 0, { weight: '700', style: 'italic' });
    expect(changed.design.fonts[0].files[0]).toEqual({
      file: 'fonts/club-serif.woff2',
      weight: '700',
      style: 'italic',
    });
    const cleared = setFontFile(draft(), 'Club Serif', 0, { weight: '' });
    expect(cleared.design.fonts[0].files[0]).toEqual({
      file: 'fonts/club-serif.woff2',
      style: 'normal',
    });
    expect(draft().design.fonts[0].files[0].weight).toBe('400 700');
  });

  it('finds texts with little contrast to the paper, without a background', () => {
    const design = clubFrame().design;
    const pale = replaceField(design, 1, {
      ...design.fields[1],
      color: '#eeeeee',
    } as CertificateField);
    expect(lowContrastFields(pale)).toEqual([]);
    const { background: _, ...plain } = pale;
    expect(lowContrastFields(plain)).toEqual([1]);
    const values = {
      ...newField('values', 'landscape'),
      label_color: '#f0f0f0',
    } as CertificateField;
    expect(lowContrastFields({ ...plain, fields: [values] })).toEqual([0]);
    expect(lowContrastFields({ ...plain, paper: '#000000', fields: [values] })).toEqual([0]);
  });
});
