import { describe, expect, it, vi } from 'vitest';
import { ApiError, type CertificateDesignChange, type CertificateDesignDetail } from '../api';
import { designs } from '../certificates';
import { namedPaths } from '../certificateEditor';
import { translate, type Language, type MessageKey, type Params } from '../i18n';
import { builtinFieldDesign, builtinFieldDesigns } from './builtin';
import { builtinCopyName, copyableBuiltins, copyBuiltinDesign } from './builtinCopy';

const tIn = (language: Language) => (key: MessageKey, params?: Params) =>
  translate(language, key, params);
const t = tIn('en');

/** The service's calls a copy makes, written down as made. */
function fakeApi(made = 'classic-copy/certificate') {
  const calls: string[] = [];
  const answer = (id: string): CertificateDesignDetail => ({
    ...builtinFieldDesign('classic'),
    id,
    own: true,
  });
  const api = {
    createCertificateDesign: vi.fn(async (name: string, copyOf?: string | null) => {
      calls.push(`create ${name} ${copyOf ?? '-'}`);
      return answer(made);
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
    deleteExtension: vi.fn(async (id: string) => {
      calls.push(`delete package ${id}`);
    }),
  };
  return { api, calls };
}

/** The UI's files, as fetch gives them: an SVG image naming its address. */
const served = vi.fn(
  async (url: string) =>
    new Response(`<svg xmlns="http://www.w3.org/2000/svg"><desc>${url}</desc></svg>`, {
      headers: { 'Content-Type': 'image/svg+xml' },
    }),
);

describe('the designs built in to copy', () => {
  it('are the field designs, in the order of the designs built in', () => {
    const copyable = copyableBuiltins();
    expect([...copyable].sort()).toEqual(Object.keys(builtinFieldDesigns).sort());
    expect(copyable).toEqual(designs.filter((name) => copyable.includes(name as never)));
  });

  it('copy under their name in the language of the UI', () => {
    expect(builtinCopyName(t, 'classic')).toBe('Classic (copy)');
    expect(builtinCopyName(tIn('de'), 'classic')).toBe('Klassisch (Kopie)');
  });
});

describe('copying a design built in', () => {
  it('makes a design, puts the images the design names from the UI, then sends the design', async () => {
    const { api, calls } = fakeApi();
    served.mockClear();
    const made = await copyBuiltinDesign(api, 'classic', t, served);
    const builtin = builtinFieldDesign('classic');
    const paths = namedPaths(builtin.design);
    expect(paths.length).toBeGreaterThan(0);
    expect(calls).toEqual([
      'create Classic (copy) -',
      ...paths.map((path) => `put classic-copy/certificate ${path}`),
      'update classic-copy/certificate Classic (copy)',
    ]);
    expect(made.id).toBe('classic-copy/certificate');
    // Each image fetched where the UI serves it, and put as it came.
    expect(served.mock.calls.map(([url]) => url)).toEqual(paths.map((path) => builtin.files[path]));
    for (const [index, path] of paths.entries()) {
      const file = api.putCertificateFile.mock.calls[index][2];
      expect(file.type).toBe('image/svg+xml');
      expect(await file.text()).toContain(builtin.files[path]);
    }
    // The design as it is built in, nothing left out.
    expect(api.updateCertificateDesign.mock.calls[0][1].design).toEqual(builtin.design);
  });

  it('copies a design without images with its design alone', async () => {
    const { api, calls } = fakeApi('minimal-copy/certificate');
    expect(namedPaths(builtinFieldDesign('minimal').design)).toEqual([]);
    await copyBuiltinDesign(api, 'minimal', tIn('de'), served);
    expect(calls).toEqual([
      'create Minimalistisch (Kopie) -',
      'update minimal-copy/certificate Minimalistisch (Kopie)',
    ]);
  });

  it('makes nothing when an image cannot be loaded', async () => {
    const { api, calls } = fakeApi();
    const missing = async () => new Response('', { status: 404 });
    await expect(copyBuiltinDesign(api, 'classic', t, missing)).rejects.toThrow('404');
    expect(calls).toEqual([]);
  });

  it('deletes the package it made when the service refuses, and throws', async () => {
    const { api, calls } = fakeApi();
    api.putCertificateFile.mockRejectedValueOnce(
      new ApiError('certificate_design_invalid', undefined, { reason: 'bad_svg' }),
    );
    await expect(copyBuiltinDesign(api, 'classic', t, served)).rejects.toThrow(
      'certificate_design_invalid',
    );
    expect(calls).toEqual(['create Classic (copy) -', 'delete package classic-copy']);
  });
});
