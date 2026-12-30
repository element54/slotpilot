// The state of taking over the package of a series
// (SeriesPackageImport.svelte): what was sent, who of it is who here, what
// the service would do and what was chosen of that. It lives as long as
// the page: a package holds birth dates, so nothing of it stays behind.

import {
  ApiError,
  type Api,
  type MatchKind,
  type SeriesPackageImported,
  type SeriesPackagePreview,
  type SeriesPackageSide,
  type SeriesPackageUpload,
} from './api';
import { Latest } from './latest';
import {
  anyChosen,
  choicesOf,
  fittingChoices,
  matchProblem,
  newChoices,
  stepsFor,
  withMatch,
  withOrWithout,
  type Choices,
  type Here,
  type PackageStep,
} from './seriesPackage';

/** How long a change in the preview waits for another before the service
 * is asked again. */
const SETTLE_MS = 300;

const codeOf = (error: unknown) => (error instanceof ApiError ? error.code : null);

export class PackageImport {
  step = $state<PackageStep>('file');
  /** The name of the file sent. */
  file = $state('');
  /** The bytes sent and those to send, while the file goes up. */
  sending = $state.raw<{ done: number; total: number } | null>(null);
  /** The service checks what it was sent. */
  reading = $state(false);
  upload = $state.raw<SeriesPackageUpload | null>(null);
  here = $state.raw<Here>({ drivers: [], cars: [], teams: [] });
  choices = $state.raw<Choices>(newChoices());
  preview = $state.raw<SeriesPackagePreview | null>(null);
  /** The preview is not of the choices as they are now. */
  previewing = $state(false);
  importing = $state(false);
  done = $state.raw<SeriesPackageImported | null>(null);
  /** Something here changed since the preview, which was made again. */
  outdated = $state(false);
  error = $state.raw<unknown>(null);

  readonly content = $derived(this.upload?.content ?? null);
  readonly steps = $derived(stepsFor(this.content));
  readonly problem = $derived(
    this.content === null ? null : matchProblem(this.content, this.choices),
  );
  /** Whether it can be taken over as shown. */
  readonly ready = $derived(
    this.preview !== null && !this.previewing && !this.importing && this.problem === null,
  );
  /** Whether leaving would lose what was chosen by hand. */
  readonly dirty = $derived(
    this.upload !== null && this.done === null && !this.importing && anyChosen(this.choices),
  );

  readonly #api: Api;
  readonly #settleMs: number;
  readonly #previews = new Latest();
  #timer: ReturnType<typeof setTimeout> | undefined;
  #abort: AbortController | null = null;
  #closed = false;

  constructor(api: Api, settleMs = SETTLE_MS) {
    this.#api = api;
    this.#settleMs = settleMs;
  }

  /** Sends a package, in place of the one before. */
  async send(file: File): Promise<void> {
    if (this.sending !== null || this.reading || this.importing) return;
    this.#closed = false;
    this.#forget();
    this.error = null;
    this.file = file.name;
    this.sending = { done: 0, total: file.size };
    const abort = new AbortController();
    this.#abort = abort;
    let sent: string | null = null;
    try {
      const upload = await this.#api.uploadSeriesPackage(
        file,
        (bytes) => {
          const done = Math.min(bytes, file.size);
          // All of it is there: from here on the service reads it.
          this.reading = done === file.size;
          this.sending = { done, total: file.size };
        },
        abort.signal,
      );
      sent = upload.id;
      const here = await this.#readHere();
      if (!abort.signal.aborted) {
        this.here = here;
        this.upload = upload;
        sent = null;
      }
    } catch (error) {
      if (!abort.signal.aborted) this.error = error;
    } finally {
      this.sending = null;
      this.reading = false;
      this.#abort = null;
      if (sent !== null) this.#delete(sent);
    }
    if (this.upload !== null) this.open(this.steps[1]);
  }

  cancelSending() {
    this.#abort?.abort();
  }

  /** Whether `step` can be opened as things are. */
  canOpen(step: PackageStep): boolean {
    if (this.sending !== null || this.importing || this.done !== null) return false;
    if (step === 'file') return true;
    if (this.upload === null) return false;
    return step === 'match' || this.problem === null;
  }

  open(step: PackageStep) {
    if (!this.canOpen(step)) return;
    this.step = step;
    this.error = null;
    this.outdated = false;
    if (step === 'preview' && this.preview === null) void this.refresh();
  }

  /** The step after or before the one shown. */
  beside(by: 1 | -1): PackageStep | null {
    return this.steps[this.steps.indexOf(this.step) + by] ?? null;
  }

  /** Says who somebody of the package is here; `null`: a new one. */
  match(kind: MatchKind, uuid: string, target: number | null) {
    this.choices = withMatch(this.choices, kind, uuid, target);
    // The preview is of others now: it is made again once it is opened.
    this.#stale();
    this.preview = null;
  }

  takeSide(uuid: string, side: SeriesPackageSide) {
    this.#choose({ conflicts: { ...this.choices.conflicts, [uuid]: side } });
  }

  leaveOut(uuid: string, out: boolean) {
    this.#choose({ leaveOut: withOrWithout(this.choices.leaveOut, uuid, out) });
  }

  takeDeleted(uuid: string, take: boolean) {
    this.#choose({ takeDeleted: withOrWithout(this.choices.takeDeleted, uuid, take) });
  }

  /** Asks what the choices as they are now would do. */
  async refresh(): Promise<void> {
    const { upload } = this;
    if (upload === null || this.problem !== null) return;
    clearTimeout(this.#timer);
    const isLatest = this.#previews.begin();
    this.previewing = true;
    this.error = null;
    try {
      const choices = choicesOf(upload.content, this.choices);
      const preview = await this.#api.previewSeriesPackage(upload.id, choices);
      if (isLatest()) this.preview = preview;
    } catch (error) {
      if (!isLatest()) return;
      this.preview = null;
      this.#failed(error);
    } finally {
      if (isLatest()) this.previewing = false;
    }
  }

  /** Takes it over as the preview shows it. */
  async run(): Promise<void> {
    const { upload, preview } = this;
    if (upload === null || preview === null || !this.ready) return;
    this.importing = true;
    this.error = null;
    this.outdated = false;
    try {
      const choices = choicesOf(upload.content, this.choices);
      const order = { state: preview.state, choices };
      this.done = await this.#api.importSeriesPackage(upload.id, order);
      this.#delete(upload.id);
    } catch (error) {
      if (this.#closed) {
        this.#delete(upload.id);
        return;
      }
      this.importing = false;
      if (codeOf(error) === 'series_package_outdated') await this.#again();
      else this.#failed(error);
    } finally {
      this.importing = false;
    }
  }

  /** For a page that goes away, or is about to: what was sent is deleted.
   * An import goes on, and deletes it once it is over. */
  close() {
    this.#closed = true;
    this.cancelSending();
    if (this.importing || this.done !== null) return;
    this.#forget();
    this.step = 'file';
  }

  /** Something here is not as it was: who is known now, and what would
   * change, with the choices that still fit. */
  async #again(): Promise<void> {
    const { upload } = this;
    if (upload === null) return;
    this.previewing = true;
    try {
      const [again, here] = await Promise.all([
        this.#api.seriesPackageUpload(upload.id),
        this.#readHere(),
      ]);
      this.here = here;
      this.upload = again;
      this.choices = fittingChoices(this.choices, again.content, here);
      this.preview = null;
    } catch (error) {
      this.previewing = false;
      this.#failed(error);
      return;
    }
    this.outdated = true;
    this.previewing = false;
    if (this.problem !== null) this.step = 'match';
    else await this.refresh();
  }

  async #readHere(): Promise<Here> {
    const [drivers, cars, teams] = await Promise.all([
      this.#api.drivers(),
      this.#api.cars(),
      this.#api.teams(),
    ]);
    return { drivers, cars, teams };
  }

  #choose(change: Partial<Choices>) {
    this.choices = { ...this.choices, ...change };
    this.#stale();
    this.outdated = false;
    this.previewing = true;
    this.#timer = setTimeout(() => void this.refresh(), this.#settleMs);
  }

  #stale() {
    clearTimeout(this.#timer);
    this.#previews.drop();
    this.previewing = false;
  }

  /** Lets go of what was sent, here and on the service. */
  #forget() {
    const { upload } = this;
    this.#stale();
    this.upload = null;
    this.preview = null;
    this.outdated = false;
    this.choices = newChoices();
    if (upload !== null) this.#delete(upload.id);
  }

  #delete(id: string) {
    // It would go by itself after a while too.
    void this.#api.deleteSeriesPackage(id).catch(() => {});
  }

  #failed(error: unknown) {
    this.error = error;
    if (codeOf(error) !== 'unknown_upload') return;
    this.upload = null;
    this.preview = null;
    this.choices = newChoices();
    this.step = 'file';
  }
}
