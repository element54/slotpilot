// The state of a data import being prepared (DataImportWizard.svelte): what
// was sent, read and chosen, and what the service says to it. The draft is
// kept in the browser's tab (`DraftStore`), so leaving the page or loading
// it again goes on where it was, as long as the service has the files.

import {
  ApiError,
  type Api,
  type DataImportPreview,
  type DataImportProgress,
  type DataImportReport,
  type ImportUpload,
  type SourceContent,
  type SourceFormat,
} from './api';
import {
  archiveOf,
  choiceOf,
  choiceProblem,
  fittingDraft,
  formatsOf,
  newDraft,
  parseDraft,
  sourceFolders,
  fileNames,
  stepsOf,
  tooLarge,
  withFormat,
  type Draft,
  type ImportStep,
  type SourceFolder,
} from './dataImport';
import { Latest } from './latest';

/** Where the draft is kept. */
export interface DraftStore {
  load(): string | null;
  save(draft: string): void;
}

const DRAFT_KEY = 'slotpilot.data-import';

/** The browser tab's own storage; without one the draft lives as long as
 * the page. */
export const tabStore: DraftStore = {
  load() {
    try {
      return sessionStorage.getItem(DRAFT_KEY);
    } catch {
      return null;
    }
  },
  save(draft) {
    try {
      sessionStorage.setItem(DRAFT_KEY, draft);
    } catch {
      // Kept in memory only.
    }
  },
};

/** What the files picked are, before they are sent. */
export type SourceCheck =
  | { kind: 'archive'; file: File }
  /** Files of the format in one folder or several, one of which has to be
   * chosen. */
  | { kind: 'folders'; folders: SourceFolder[] }
  /** Nothing of the format, but of these. */
  | { kind: 'other'; formats: SourceFormat[] }
  | { kind: 'nothing' }
  | { kind: 'too_large' };

/** An import made, as the last step shows it. */
export interface Made {
  id: number;
  report: DataImportReport;
}

/** How often the service is asked how far an import got. */
const PROGRESS_MS = 500;
/** How long a change of the choice waits for another before the service is
 * asked again. */
const SETTLE_MS = 300;

const isNetworkError = (error: unknown) => error instanceof ApiError && error.code === 'network';

export class ImportWizard {
  draft = $state.raw<Draft>(newDraft());
  formats = $state.raw<SourceFormat[] | null>(null);
  /** The files picked, as long as this page has them. */
  files = $state.raw<readonly File[]>([]);
  upload = $state.raw<ImportUpload | null>(null);
  /** The bytes sent and those to send, while files go up. */
  sending = $state.raw<{ done: number; total: number } | null>(null);
  /** The service reads the files. */
  reading = $state(false);
  content = $state.raw<SourceContent | null>(null);
  preview = $state.raw<DataImportPreview | null>(null);
  /** The preview is not of the choice as it is now. */
  previewing = $state(false);
  /** The service deleted the files as they were not used for a while. */
  expired = $state(false);
  /** An import runs, begun here or before the page was loaded again. */
  progress = $state.raw<DataImportProgress | null>(null);
  made = $state.raw<Made | null>(null);
  /** An import begun before is over and nothing was made. */
  lost = $state(false);
  error = $state.raw<unknown>(null);

  readonly format = $derived(
    this.formats?.find((format) => format.id === this.draft.format) ?? null,
  );
  readonly steps = $derived(stepsOf(this.format));
  readonly check = $derived(this.#checkFiles());
  readonly problem = $derived(choiceProblem(this.draft, this.content));

  readonly #api: Api;
  readonly #store: DraftStore;
  readonly #previews = new Latest();
  readonly #wait: (ms: number) => Promise<void>;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #abort: AbortController | null = null;
  #closed = false;

  constructor(
    api: Api,
    store: DraftStore = tabStore,
    wait: (ms: number) => Promise<void> = (ms) => new Promise((done) => setTimeout(done, ms)),
  ) {
    this.#api = api;
    this.#store = store;
    this.#wait = wait;
    this.draft = parseDraft(store.load());
  }

  /** Whether the import can begin: the choice fits together, and what it
   * does is known. */
  readonly ready = $derived(
    this.problem === null &&
      !this.previewing &&
      (this.preview !== null || this.format?.preview === false),
  );

  /** Changes the draft and keeps it. */
  change(change: Partial<Draft>) {
    this.draft = { ...this.draft, ...change };
    this.#keep(this.draft);
  }

  /** Changes what is imported, so the preview is asked for again once the
   * last change is a moment ago. */
  choose(change: Partial<Draft>) {
    this.change(change);
    this.#previews.drop();
    clearTimeout(this.#timer);
    if (this.format?.preview !== true || this.content === null) return;
    this.previewing = this.problem === null;
    if (this.previewing) this.#timer = setTimeout(() => void this.refresh(), SETTLE_MS);
  }

  /** Whether `step` can be opened as things are. */
  canOpen(step: ImportStep): boolean {
    if (this.progress !== null || this.sending !== null) return false;
    if (step === 'format') return true;
    if (this.format === null) return false;
    if (step === 'source') return true;
    if (this.reading || !this.#sourceReady()) return false;
    return step === 'choice' || this.problem === null;
  }

  open(step: ImportStep) {
    if (!this.canOpen(step)) return;
    this.error = null;
    this.change({ step });
  }

  /** The step after or before the one shown. */
  beside(by: 1 | -1): ImportStep | null {
    return this.steps[this.steps.indexOf(this.draft.step) + by] ?? null;
  }

  /** Goes on where the draft was left: the formats, the files the service
   * still has, an import still running. */
  async load(): Promise<void> {
    this.error = null;
    try {
      this.formats = await this.#api.importFormats();
      if (this.draft.format !== null && this.format === null) this.change(newDraft());
      if (this.draft.before !== null) {
        await this.#follow(this.draft.before);
        return;
      }
      if (this.draft.upload === null) {
        if (this.draft.step !== 'format') this.change({ step: 'source' });
        return;
      }
      if (this.content !== null) return;
      this.upload = await this.#api.importUpload(this.draft.upload);
      await this.read();
      if (!this.canOpen(this.draft.step)) this.change({ step: 'source' });
    } catch (error) {
      this.#failed(error);
    }
  }

  /** Chooses the format; files sent already are read as it if they fit. */
  async setFormat(format: SourceFormat): Promise<void> {
    if (format.id === this.draft.format) return;
    this.error = null;
    if (this.#fits(format)) return this.readAs(format);
    this.#forgetUpload();
    this.change(withFormat(this.draft, format));
  }

  pick(files: readonly File[]) {
    this.error = null;
    this.expired = false;
    this.files = files;
  }

  /** Sends what the format needs of the files picked: the archive, or the
   * files of `folder`. */
  async send(folder?: SourceFolder): Promise<void> {
    const check = this.check;
    if (this.format === null || this.sending !== null) return;
    const archive = check?.kind === 'archive' ? check.file : null;
    const chosen = folder ?? (check?.kind === 'folders' ? check.folders[0] : undefined);
    if (archive === null && chosen === undefined) return;
    const files = archive ? [archive] : (chosen?.files ?? []);
    const other = archive
      ? undefined
      : formatsOf(this.formats ?? [], this.files).find((format) => format.id !== this.format?.id);
    this.#forgetUpload();
    this.error = null;
    this.expired = false;
    const total = files.reduce((sum, file) => sum + file.size, 0);
    this.sending = { done: 0, total };
    const abort = new AbortController();
    this.#abort = abort;
    try {
      let upload = await this.#api.createImportUpload();
      const { id } = upload;
      try {
        let done = 0;
        for (const file of files) {
          const base = done;
          upload = await this.#api.addImportFile(
            id,
            file.webkitRelativePath || file.name,
            file,
            (bytes) => (this.sending = { done: base + Math.min(bytes, file.size), total }),
            abort.signal,
          );
          done += file.size;
        }
      } catch (error) {
        void this.#api.deleteImportUpload(id).catch(() => {});
        throw error;
      }
      this.upload = upload;
      const sent = archive?.name ?? (chosen?.folder || fileNames(files));
      const fits = upload.fits.find((fit) => fit.format !== this.draft.format)?.format;
      this.change({ upload: id, sent, also: other?.id ?? fits ?? null });
    } catch (error) {
      if (!abort.signal.aborted) this.#failed(error);
      return;
    } finally {
      this.sending = null;
      this.#abort = null;
    }
    await this.read();
  }

  /** Breaks sending off. */
  cancelSending() {
    this.#abort?.abort();
  }

  /** The files sent, as the format reads them; `null` if it cannot. */
  readonly fit = $derived(
    this.upload?.fits.find((fit) => fit.format === this.draft.format) ?? null,
  );

  /** Formats the files sent fit, if the one chosen is not among them. */
  readonly fitsInstead = $derived(
    this.upload === null || this.fit !== null
      ? []
      : (this.formats ?? []).filter((format) =>
          this.upload?.fits.some((fit) => fit.format === format.id),
        ),
  );

  /** Reads the files as another format they fit. */
  async readAs(format: SourceFormat): Promise<void> {
    const { upload, sent } = this.draft;
    const also = this.upload?.fits.find((fit) => fit.format !== format.id)?.format ?? null;
    clearTimeout(this.#timer);
    this.#previews.drop();
    this.previewing = false;
    this.content = null;
    this.preview = null;
    this.change({ ...withFormat(this.draft, format), upload, sent, also });
    await this.read();
  }

  /** Has the service read the files sent. */
  async read(): Promise<void> {
    const { upload, format } = this.draft;
    if (upload === null || format === null || this.fit === null) return;
    if (this.format?.preview !== true) return;
    this.reading = true;
    this.error = null;
    try {
      const content = await this.#api.importContent(upload, format);
      if (this.draft.upload !== upload || this.draft.format !== format) return;
      this.content = content;
      this.change(fittingDraft(this.draft, content));
    } catch (error) {
      this.#failed(error);
      return;
    } finally {
      this.reading = false;
    }
    if (this.problem === null) await this.refresh();
  }

  /** Asks what the choice as it is now would do. */
  async refresh(): Promise<void> {
    const { upload } = this.draft;
    if (upload === null || this.format === null || this.content === null) return;
    const isLatest = this.#previews.begin();
    this.previewing = true;
    this.error = null;
    try {
      const choice = choiceOf(this.draft, this.format, this.content);
      const preview = await this.#api.previewDataImport(upload, this.format.id, choice);
      if (isLatest()) this.preview = preview;
    } catch (error) {
      if (isLatest()) {
        this.preview = null;
        this.#failed(error);
      }
    } finally {
      if (isLatest()) this.previewing = false;
    }
  }

  /** Imports. */
  async run(): Promise<void> {
    const { upload } = this.draft;
    if (upload === null || this.format === null || this.progress !== null) return;
    this.error = null;
    this.lost = false;
    this.progress = { running: true, done: 0, total: 0 };
    let over = false;
    try {
      const before = (await this.#api.dataImports()).map((made) => made.id);
      this.change({ before });
      const choice = choiceOf(this.draft, this.format, this.content);
      const done = this.#api.runDataImport(upload, this.format.id, choice);
      void this.#watch(() => over);
      const { import: id, report } = await done;
      over = true;
      this.#finished({ id, report });
    } catch (error) {
      over = true;
      const { before } = this.draft;
      if (before !== null && isNetworkError(error)) {
        // It may go on without this page.
        await this.#follow(before).catch((error: unknown) => this.#failed(error));
        return;
      }
      this.change({ before: null });
      this.#failed(error);
    } finally {
      this.progress = null;
    }
  }

  /** Begins anew, with the files at hand read as `format` if given. */
  async startOver(format?: SourceFormat): Promise<void> {
    const files = this.files;
    const { upload, sent } = this.draft;
    const again = format !== undefined && this.#fits(format);
    if (!again) this.#forgetUpload();
    this.content = null;
    this.preview = null;
    this.previewing = false;
    this.made = null;
    this.lost = false;
    this.expired = false;
    this.error = null;
    this.files = format ? files : [];
    if (format === undefined) {
      this.change(newDraft());
      return;
    }
    const draft = { ...withFormat(newDraft(), format), step: 'source' as const };
    this.change(again ? { ...draft, upload, sent } : draft);
    if (!again) return;
    await this.read();
    this.open('choice');
  }

  /** For a page that goes away. An import goes on; the draft as it was then
   * says that one runs, for the page opened next. */
  close() {
    this.#closed = true;
    clearTimeout(this.#timer);
    this.cancelSending();
  }

  /** Whether the files sent can be read as `format`. */
  #fits(format: SourceFormat): boolean {
    return this.upload?.fits.some((fit) => fit.format === format.id) ?? false;
  }

  /** An import was made: a page loaded again begins a new one. */
  #finished(made: Made) {
    this.made = made;
    this.draft = { ...this.draft, before: null };
    this.#keep(newDraft());
  }

  #keep(draft: Draft) {
    if (!this.#closed) this.#store.save(JSON.stringify(draft));
  }

  #sourceReady(): boolean {
    if (this.draft.upload === null || this.fit === null) return false;
    return this.format?.preview !== true || this.content !== null;
  }

  #checkFiles(): SourceCheck | null {
    if (this.format === null || this.files.length === 0) return null;
    const archive = archiveOf(this.files);
    if (archive !== null) {
      return tooLarge(this.files) ? { kind: 'too_large' } : { kind: 'archive', file: archive };
    }
    const folders = sourceFolders(this.format, this.files);
    if (folders.length === 0) {
      const formats = formatsOf(this.formats ?? [], this.files);
      return formats.length > 0 ? { kind: 'other', formats } : { kind: 'nothing' };
    }
    const fitting = folders.filter((folder) => !tooLarge(folder.files));
    return fitting.length > 0 ? { kind: 'folders', folders: fitting } : { kind: 'too_large' };
  }

  /** Lets go of the files sent, here and on the service. */
  #forgetUpload() {
    const { upload } = this.draft;
    clearTimeout(this.#timer);
    this.#previews.drop();
    this.upload = null;
    this.content = null;
    this.preview = null;
    this.previewing = false;
    if (upload === null) return;
    this.change({ upload: null, sent: '', also: null });
    // It would go by itself after a while too.
    void this.#api.deleteImportUpload(upload).catch(() => {});
  }

  #failed(error: unknown) {
    if (error instanceof ApiError && error.code === 'unknown_upload') {
      this.upload = null;
      this.content = null;
      this.preview = null;
      this.expired = true;
      this.change({ upload: null, step: 'source' });
      return;
    }
    this.error = error;
  }

  async #watch(over: () => boolean): Promise<void> {
    for (;;) {
      await this.#wait(PROGRESS_MS);
      if (over()) return;
      const progress = await this.#api.dataImportProgress().catch(() => null);
      if (over()) return;
      if (progress?.running) this.progress = progress;
    }
  }

  /** Waits for an import begun before the page was loaded again, and finds
   * out whether it was made. */
  async #follow(before: number[]): Promise<void> {
    this.progress = { running: true, done: 0, total: 0 };
    try {
      for (;;) {
        // While the service is not reached, it is asked again.
        const progress = await this.#api.dataImportProgress().catch((error: unknown) => {
          if (!isNetworkError(error)) throw error;
          return null;
        });
        if (progress?.running === false) break;
        if (progress !== null) this.progress = progress;
        await this.#wait(PROGRESS_MS);
      }
      const imports = await this.#api.dataImports();
      const made = imports.find((each) => !before.includes(each.id));
      if (made) {
        this.#finished({ id: made.id, report: made.report });
        return;
      }
      this.change({ before: null });
      this.lost = true;
    } finally {
      this.progress = null;
    }
    // Back to the choice, if the files are still there.
    await this.load();
  }
}
