import { describe, expect, it, vi } from 'vitest';
import { ApiError, type Api, type SeriesPackageUpload } from './api';
import { PackageImport } from './seriesPackageImport.svelte';
import {
  driverHere,
  packageContent,
  packageItem,
  packagePreview,
  unknown,
} from './testSeriesPackage';

const zip = { name: 'cup.zip', size: 100 } as File;
const upload = (content = packageContent()): SeriesPackageUpload => ({
  id: 'u1',
  expires_at: '',
  content,
});
const imported = {
  backup: 'slotpilot-backup-1.zip',
  series: { id: 3, name: 'Winter Cup' },
  counts: {},
  notes: [],
};

function service(content = packageContent()) {
  return {
    uploadSeriesPackage: vi.fn(async (_file: File, onsent: (bytes: number) => void) => {
      onsent(100);
      return upload(content);
    }),
    seriesPackageUpload: vi.fn(async () => upload(content)),
    deleteSeriesPackage: vi.fn(async () => {}),
    previewSeriesPackage: vi.fn(async () =>
      packagePreview({ days: [packageItem('d', 'new')], drivers: [packageItem('x', 'conflict')] }),
    ),
    importSeriesPackage: vi.fn(async () => imported),
    drivers: vi.fn(async () => [driverHere(1), driverHere(2)]),
    cars: vi.fn(async () => []),
    teams: vi.fn(async () => []),
  };
}

const workOf = (api: ReturnType<typeof service>) => new PackageImport(api as unknown as Api, 0);
const settled = () => new Promise<void>((done) => setTimeout(done, 5));
const open = packageContent({ drivers: [unknown('a', 'open', [1, 2])] });

describe('taking over the package of a series', () => {
  it('goes straight to the preview when everybody is known', async () => {
    const api = service();
    const work = workOf(api);
    await work.send(zip);
    await settled();
    expect(work.step).toBe('preview');
    expect(work.ready).toBe(true);
    await work.run();
    expect(api.importSeriesPackage).toHaveBeenCalledWith('u1', {
      state: 'st1',
      choices: expect.objectContaining({ drivers: {} }),
    });
    expect(work.done).toEqual(imported);
    expect(api.deleteSeriesPackage).toHaveBeenCalledTimes(1);
  });

  it('waits until it is said who somebody is', async () => {
    const api = service(open);
    const work = workOf(api);
    await work.send(zip);
    expect(work.step).toBe('match');
    expect(work.canOpen('preview')).toBe(false);
    work.open('preview');
    expect(work.step).toBe('match');
    work.match('drivers', 'a', 2);
    work.open('preview');
    await settled();
    expect(api.previewSeriesPackage).toHaveBeenCalledWith(
      'u1',
      expect.objectContaining({ drivers: { a: 2 } }),
    );
  });

  it('keeps the choices a step back, and asks anew only for others', async () => {
    const api = service(open);
    const work = workOf(api);
    await work.send(zip);
    work.match('drivers', 'a', 2);
    work.open('preview');
    await settled();
    work.takeSide('x', 'there');
    expect(work.ready).toBe(false);
    await settled();
    expect(work.ready).toBe(true);
    work.open('match');
    expect(work.choices.matches.drivers).toEqual({ a: 2 });
    work.open('preview');
    await settled();
    expect(api.previewSeriesPackage).toHaveBeenCalledTimes(2);
    work.open('match');
    work.match('drivers', 'a', 1);
    work.open('preview');
    await settled();
    expect(api.previewSeriesPackage).toHaveBeenLastCalledWith(
      'u1',
      expect.objectContaining({ drivers: { a: 1 }, conflicts: { x: 'there' } }),
    );
  });

  it('makes the preview again when something here changed meanwhile, and says so', async () => {
    const api = service(open);
    api.importSeriesPackage.mockRejectedValueOnce(new ApiError('series_package_outdated'));
    const work = workOf(api);
    await work.send(zip);
    work.match('drivers', 'a', 2);
    work.open('preview');
    await settled();
    // Meanwhile the driver chosen was deleted here.
    api.drivers.mockResolvedValue([driverHere(1)]);
    await work.run();
    expect(work.outdated).toBe(true);
    expect(work.error).toBeNull();
    expect(work.step).toBe('match');
    work.match('drivers', 'a', 1);
    work.open('preview');
    await settled();
    await work.run();
    expect(work.done).not.toBeNull();
  });

  it('begins anew once the service no longer has the file', async () => {
    const api = service();
    api.previewSeriesPackage.mockRejectedValueOnce(new ApiError('unknown_upload'));
    const work = workOf(api);
    await work.send(zip);
    await settled();
    expect(work.step).toBe('file');
    expect(work.error).toMatchObject({ code: 'unknown_upload' });
    expect(work.canOpen('preview')).toBe(false);
  });

  it('says why a file is refused', async () => {
    const api = service();
    api.uploadSeriesPackage.mockRejectedValueOnce(new ApiError('invalid_series_package'));
    const work = workOf(api);
    await work.send(zip);
    expect(work.error).toMatchObject({ code: 'invalid_series_package' });
    expect(work.sending).toBeNull();
    expect(work.step).toBe('file');
  });

  it('deletes what was sent when the page goes away or another file comes', async () => {
    const api = service(open);
    const work = workOf(api);
    await work.send(zip);
    expect(work.dirty).toBe(false);
    work.match('drivers', 'a', 2);
    expect(work.dirty).toBe(true);
    await work.send(zip);
    expect(api.deleteSeriesPackage).toHaveBeenCalledTimes(1);
    expect(work.dirty).toBe(false);
    work.match('drivers', 'a', 2);
    work.close();
    expect(api.deleteSeriesPackage).toHaveBeenCalledTimes(2);
    // Nothing left to ask about, and the page's end deletes nothing twice.
    expect(work.dirty).toBe(false);
    work.close();
    expect(api.deleteSeriesPackage).toHaveBeenCalledTimes(2);
  });

  it('deletes what arrives after the page went away', async () => {
    const api = service();
    const work = workOf(api);
    const sending = work.send(zip);
    work.close();
    await sending;
    expect(api.deleteSeriesPackage).toHaveBeenCalledWith('u1');
    expect(work.upload).toBeNull();
    expect(work.error).toBeNull();
  });

  it('leaves the file to an import that goes on without the page', async () => {
    const api = service();
    let finish = () => {};
    api.importSeriesPackage.mockImplementationOnce(
      () => new Promise((done) => (finish = () => done(imported))),
    );
    const work = workOf(api);
    await work.send(zip);
    await settled();
    const running = work.run();
    work.close();
    expect(api.deleteSeriesPackage).not.toHaveBeenCalled();
    finish();
    await running;
    expect(api.deleteSeriesPackage).toHaveBeenCalledTimes(1);
  });
});
