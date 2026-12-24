import { describe, expect, it, vi } from 'vitest';
import { ApiError, type Api, type SourceContent, type SourceFormat } from './api';
import { newDraft, type Draft } from './dataImport';
import { ImportWizard, type DraftStore } from './dataImportWizard.svelte';

const format = (id: string, files: string[]): SourceFormat => ({
  id,
  name: id,
  older_versions: false,
  folder: 'C:\\Club',
  files: files.map((name) => ({ name, with: null })),
  preview: true,
  delivers: ['names', 'races', 'series'],
});
const one = format('one', ['clubdata', 'clubstats']);
const two = format('two', ['Races.TB']);

const content: SourceContent = {
  zone: 'UTC',
  first_day: null,
  last_day: null,
  names: [],
  tracks: [],
  not_taken: [],
  warnings: [],
};

const file = (path: string, size = 10) =>
  ({ name: path.split('/').pop(), size, webkitRelativePath: path }) as unknown as File;

/** A service with one upload that fits `fits`. */
function service(fits: string[] = ['one']) {
  const upload = {
    id: 'u1',
    expires_at: '',
    fits: fits.map((id) => ({ format: id, missing: [] })),
  };
  const report = { kinds: { races: { new: 3 } }, laps: 30 };
  return {
    importFormats: vi.fn(async () => [one, two]),
    createImportUpload: vi.fn(async () => ({ ...upload, fits: [] })),
    importUpload: vi.fn(async () => upload),
    deleteImportUpload: vi.fn(async () => {}),
    addImportFile: vi.fn(
      async (_id: string, _name: string, of: File, onsent: (bytes: number) => void) => {
        onsent(of.size);
        return upload;
      },
    ),
    importContent: vi.fn(async () => content),
    previewDataImport: vi.fn(async () => ({ report, races: [], names: [] })),
    runDataImport: vi.fn(async () => ({ import: 7, report })),
    dataImports: vi.fn(async (): Promise<unknown[]> => [{ id: 6 }]),
    dataImportProgress: vi.fn(async () => ({ running: false, done: 0, total: 0 })),
  };
}

function store(draft?: Partial<Draft>): DraftStore & { draft: () => Draft } {
  let kept = draft ? JSON.stringify({ ...newDraft(), ...draft }) : null;
  return {
    load: () => kept,
    save: (next) => (kept = next),
    draft: () => JSON.parse(kept ?? 'null') as Draft,
  };
}

const soon = () => new Promise<void>((done) => setTimeout(done));
const wizardOf = (api: unknown, kept = store()) => new ImportWizard(api as Api, kept, soon);

/** A wizard with the files of `one` sent. */
async function ready(api = service(), kept = store()) {
  const wizard = wizardOf(api, kept);
  await wizard.load();
  await wizard.setFormat(one);
  wizard.open('source');
  wizard.pick([file('Club/clubdata'), file('Club/clubstats'), file('Club/skin.png')]);
  await wizard.send();
  return { wizard, api, kept };
}

describe('preparing an import', () => {
  it('opens a step only once the ones before it are done', async () => {
    const wizard = wizardOf(service());
    await wizard.load();
    expect(wizard.canOpen('source')).toBe(false);
    await wizard.setFormat(one);
    expect(wizard.canOpen('source')).toBe(true);
    expect(wizard.canOpen('choice')).toBe(false);
  });

  it('sends only the files of the format and reads them', async () => {
    const { wizard, api, kept } = await ready();
    expect(api.addImportFile.mock.calls.map(([, name]) => name)).toEqual([
      'Club/clubdata',
      'Club/clubstats',
    ]);
    expect(wizard.sending).toBeNull();
    expect(wizard.content).toEqual(content);
    expect(wizard.preview?.report.laps).toBe(30);
    expect(wizard.canOpen('summary')).toBe(true);
    expect(kept.draft()).toMatchObject({ upload: 'u1', sent: 'Club', also: null });
  });

  it('goes back and forth without sending again', async () => {
    const { wizard, api } = await ready();
    for (const step of ['summary', 'format', 'source', 'names'] as const) {
      wizard.open(step);
      expect(wizard.draft.step).toBe(step);
    }
    expect(api.createImportUpload).toHaveBeenCalledTimes(1);
  });

  it('says so if the files are of another format', async () => {
    const wizard = wizardOf(service());
    await wizard.load();
    await wizard.setFormat(two);
    wizard.pick([file('Club/clubdata')]);
    expect(wizard.check).toEqual({ kind: 'other', formats: [one] });
    wizard.pick([file('Club/skin.png')]);
    expect(wizard.check).toEqual({ kind: 'nothing' });
  });

  it('switches to the format an archive fits without sending it again', async () => {
    const api = service(['two']);
    const wizard = wizardOf(api);
    await wizard.load();
    await wizard.setFormat(one);
    wizard.pick([file('club.zip')]);
    await wizard.send();
    expect(wizard.fit).toBeNull();
    expect(wizard.fitsInstead).toEqual([two]);
    expect(wizard.canOpen('choice')).toBe(false);
    await wizard.setFormat(two);
    expect(api.createImportUpload).toHaveBeenCalledTimes(1);
    expect(api.importContent).toHaveBeenCalledWith('u1', 'two');
    expect(wizard.canOpen('choice')).toBe(true);
  });

  it('knows that a source holds a second format', async () => {
    const wizard = wizardOf(service());
    await wizard.load();
    await wizard.setFormat(one);
    wizard.pick([file('Club/clubdata'), file('Club/old/Races.TB')]);
    await wizard.send();
    expect(wizard.draft.also).toBe('two');
  });

  it('deletes what was sent when sending fails', async () => {
    const api = service();
    api.addImportFile.mockRejectedValue(new ApiError('import_too_large'));
    const { wizard } = await ready(api);
    expect((wizard.error as ApiError).code).toBe('import_too_large');
    expect(api.deleteImportUpload).toHaveBeenCalledWith('u1');
    expect(wizard.draft.upload).toBeNull();
    expect(wizard.canOpen('choice')).toBe(false);
  });
});

describe('going on later', () => {
  const left = { step: 'names' as const, format: 'one', upload: 'u1', sent: 'Club' };

  it('reads the files the service still has', async () => {
    const wizard = wizardOf(service(), store({ ...left, kinds: ['races'], without: ['r'] }));
    await wizard.load();
    expect(wizard.draft).toMatchObject({ step: 'names', without: ['r'] });
    expect(wizard.preview).not.toBeNull();
  });

  it('asks for the files again once they are gone, and keeps the choice', async () => {
    const kept = store({ ...left, kinds: ['races'], without: ['r'], from: '2020-01-01' });
    const api = service();
    api.importUpload.mockRejectedValue(new ApiError('unknown_upload'));
    const wizard = wizardOf(api, kept);
    await wizard.load();
    expect(wizard.expired).toBe(true);
    expect(wizard.error).toBeNull();
    const chosen = { kinds: ['races'], without: ['r'], from: '2020-01-01' };
    expect(kept.draft()).toMatchObject({ step: 'source', upload: null, ...chosen });
    wizard.pick([file('clubdata')]);
    await wizard.send();
    expect(wizard.expired).toBe(false);
    expect(api.previewDataImport).toHaveBeenCalledWith(
      'u1',
      'one',
      expect.objectContaining(chosen),
    );
  });

  it('notices in the middle that they are gone', async () => {
    const { wizard, api } = await ready();
    api.previewDataImport.mockRejectedValue(new ApiError('unknown_upload'));
    wizard.open('choice');
    await wizard.refresh();
    expect(wizard.expired).toBe(true);
    expect(wizard.draft.step).toBe('source');
    // Still at hand here.
    expect(wizard.check?.kind).toBe('folders');
  });

  it('starts anew if the format is gone', async () => {
    const wizard = wizardOf(service(), store({ ...left, format: 'old' }));
    await wizard.load();
    expect(wizard.draft).toEqual(newDraft());
  });
});

describe('importing', () => {
  it('shows the import made, and a page loaded again begins a new one', async () => {
    const { wizard, api, kept } = await ready();
    wizard.open('summary');
    await wizard.run();
    expect(api.runDataImport).toHaveBeenCalledWith('u1', 'one', {
      kinds: ['names', 'races'],
      from: null,
      to: null,
      drivers: [],
      without: [],
      again: [],
      names: {},
      tracks: {},
      records: {},
    });
    expect(wizard.made?.id).toBe(7);
    expect(wizard.progress).toBeNull();
    expect(kept.draft()).toEqual(newDraft());
  });

  it('keeps everything when it is refused', async () => {
    const { wizard, api, kept } = await ready();
    api.runDataImport.mockRejectedValue(new ApiError('backup_failed'));
    await wizard.run();
    expect((wizard.error as ApiError).code).toBe('backup_failed');
    expect(wizard.made).toBeNull();
    expect(kept.draft()).toMatchObject({ upload: 'u1', before: null });
  });

  it('finds out what became of it when the connection is lost', async () => {
    const { wizard, api } = await ready();
    const running = { running: true, done: 5, total: 9 };
    api.runDataImport.mockRejectedValue(new ApiError('network'));
    api.dataImportProgress
      .mockRejectedValueOnce(new ApiError('network'))
      .mockResolvedValueOnce(running)
      .mockResolvedValue({ ...running, running: false });
    api.dataImports
      .mockResolvedValueOnce([{ id: 6 }])
      .mockResolvedValue([{ id: 8, report: { laps: 1 } }, { id: 6 }]);
    await wizard.run();
    expect(wizard.made).toEqual({ id: 8, report: { laps: 1 } });
  });

  it('goes on following it after a reload', async () => {
    const left = {
      step: 'summary' as const,
      format: 'one',
      upload: 'u1',
      before: [6],
      kinds: ['races' as const],
    };
    const api = service();
    api.dataImports.mockResolvedValue([{ id: 9, report: { laps: 2 } }, { id: 6 }]);
    const wizard = wizardOf(api, store(left));
    await wizard.load();
    expect(wizard.made?.id).toBe(9);

    // Stopped without a trace: back to the summary, saying so.
    const none = wizardOf(service(), store(left));
    await none.load();
    expect(none.made).toBeNull();
    expect(none.lost).toBe(true);
    expect(none.draft).toMatchObject({ step: 'summary', before: null });
    expect(none.canOpen('summary')).toBe(true);
  });

  it('is found again after the page was left while it ran', async () => {
    const { wizard, api, kept } = await ready();
    let finish = (_: unknown) => {};
    api.runDataImport.mockReturnValue(
      new Promise((done) => (finish = done as typeof finish)) as never,
    );
    const run = wizard.run();
    await vi.waitFor(() => expect(kept.draft().before).toEqual([6]));
    wizard.close();
    finish({ import: 7, report: {} });
    await run;
    expect(kept.draft().before).toEqual([6]);
    api.dataImports.mockResolvedValue([{ id: 7, report: {} }]);
    const next = wizardOf(api, kept);
    await next.load();
    expect(next.made?.id).toBe(7);
  });

  it('goes on with the other format of the same source', async () => {
    const api = service(['one', 'two']);
    const { wizard } = await ready(api);
    expect(wizard.draft.also).toBe('two');
    await wizard.run();
    await wizard.startOver(two);
    expect(api.createImportUpload).toHaveBeenCalledTimes(1);
    expect(wizard.made).toBeNull();
    expect(wizard.draft).toMatchObject({ format: 'two', upload: 'u1', step: 'choice' });
    await wizard.startOver();
    expect(api.deleteImportUpload).toHaveBeenCalledWith('u1');
    expect(wizard.draft).toEqual(newDraft());
  });
});
