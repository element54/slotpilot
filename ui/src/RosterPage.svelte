<script lang="ts">
  import { changeThenReload } from './lib/change';
  import { confirmDialog } from './lib/confirm';
  import ClashList from './ClashList.svelte';
  import ComboBox from './ComboBox.svelte';
  import DataTable from './DataTable.svelte';
  import ScaleInput from './ScaleInput.svelte';
  import { formatScale, scaleProblem } from './lib/scale';
  import { carClasses, carMakers, carModels, matchingValues } from './lib/carChoice';
  import type { ComboOption } from './lib/combo';
  import {
    MAX_PHOTO_BYTES,
    rosterExportUrl,
    type Api,
    type Car,
    type CarInput,
    type Driver,
    type DriverInput,
    type ImportCounts,
    failureText,
  } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { suggestShortName } from './lib/lanes';
  import { sameEditor, type Editor } from './lib/menu';
  import {
    allChoices,
    replaceList,
    rosterClashes,
    rosterNames,
    type Clash,
    type ClashChoice,
    type RosterKind,
  } from './lib/transfer';
  import { preparePhoto, PhotoProblem } from './lib/photo';
  import type { Column } from './lib/table';
  import IconButton from './IconButton.svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Check from '@lucide/svelte/icons/check';
  import FileBraces from '@lucide/svelte/icons/file-braces';
  import FileSpreadsheet from '@lucide/svelte/icons/file-spreadsheet';
  import ImageOff from '@lucide/svelte/icons/image-off';
  import ImageUp from '@lucide/svelte/icons/image-up';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash from '@lucide/svelte/icons/trash';
  import Upload from '@lucide/svelte/icons/upload';
  import X from '@lucide/svelte/icons/x';

  interface Props {
    /** Whether the page shows the drivers or the cars. */
    kind: RosterKind;
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** The form shown instead of the table, as the address names it
     * (`null`: the table). */
    editor: Editor | null;
    /** Opens a form, as a new address. */
    onopen: (editor: Editor) => void;
    /** Goes back to the table. */
    onclose: () => void;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { kind, api, t, editor, onopen, onclose, onloginchange }: Props = $props();

  let drivers = $state<Driver[]>([]);
  let cars = $state<Car[]>([]);
  let error = $state<string | null>(null);

  const emptyDriver = (): DriverInput => ({ name: '', short_name: '', spoken_name: null });
  const emptyCar = (): CarInput => ({
    name: '',
    maker: null,
    model: null,
    scale: null,
    class: null,
  });

  /** The driver being edited (`null`: a new one) and the form's values. */
  let editingDriver = $state<number | null>(null);
  let driver = $state<DriverInput>(emptyDriver());
  /** Whether the short name still follows the name as it is typed. */
  let shortNameSuggested = $state(true);

  let editingCar = $state<number | null>(null);
  let car = $state<CarInput>(emptyCar());
  /** Whether saving the car was tried, so its scale's problem shows. */
  let carTried = $state(false);

  /** What the car form suggests for maker and class: the values the cars
   * already use (the models follow the maker typed, in the field). */
  const makers = $derived(carMakers(cars));
  const classes = $derived(carClasses(cars));
  const usedOptions = (values: string[], query: string): ComboOption[] =>
    matchingValues(values, query).map((value) => ({ value, text: value }));

  /** Whether the lists came from the service, so a form can be filled. */
  let loaded = $state(false);
  /** The form the fields were last filled for; another one fills them anew. */
  let filled: Editor | null = null;
  /** Whether the fields are filled for the form the address names. */
  let ready = $state(false);
  /** Whether the form shows instead of the table. */
  const formOpen = $derived(editor !== null && ready);

  $effect(() => {
    const shown = editor;
    if (shown === null) {
      filled = null;
      ready = false;
      return;
    }
    if (!loaded || sameEditor(filled, shown)) return;
    filled = shown;
    if (shown.kind === 'new') {
      if (kind === 'drivers') fillDriver(null);
      else fillCar(null);
    } else {
      const found =
        kind === 'drivers'
          ? drivers.find((row) => String(row.id) === shown.id)
          : cars.find((row) => String(row.id) === shown.id);
      if (found === undefined || shown.kind !== 'edit') {
        error = t('table.not_found');
        onclose();
        return;
      }
      if ('short_name' in found) fillDriver(found);
      else fillCar(found);
    }
    ready = true;
  });

  const driverColumns = $derived<Column<Driver>[]>([
    { id: 'photo', label: '' },
    { id: 'name', label: t('driver.name'), sort: (row) => row.name },
    { id: 'short_name', label: t('roster.short_name'), sort: (row) => row.short_name },
    { id: 'spoken_name', label: t('driver.spoken_name'), sort: (row) => row.spoken_name },
    { id: 'actions', label: '' },
  ]);

  const carColumns = $derived<Column<Car>[]>([
    { id: 'name', label: t('car.name'), sort: (row) => row.name },
    { id: 'maker', label: t('car.maker'), sort: (row) => row.maker },
    { id: 'model', label: t('car.model'), sort: (row) => row.model },
    {
      id: 'scale',
      label: t('car.scale'),
      sort: (row) => row.scale,
      text: (row) => (row.scale === null ? '' : formatScale(row.scale)),
      numeric: true,
    },
    { id: 'class', label: t('car.class'), sort: (row) => row.class },
    { id: 'actions', label: '' },
  ]);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  /** Runs a change, then shows the lists as the service has them. */
  async function change(work: () => Promise<unknown>): Promise<boolean> {
    error = null;
    const outcome = await changeThenReload(
      work,
      async () => {
        [drivers, cars] = await Promise.all([api.drivers(), api.cars()]);
        loaded = true;
      },
      failed,
    );
    error = outcome.error;
    return outcome.ok;
  }

  void change(async () => {});

  /** A roster file waiting for the clash choices, and what was imported. */
  let pending = $state<{ file: unknown; clashes: Clash[] } | null>(null);
  let choices = $state<Record<string, ClashChoice>>({});
  let notice = $state<string | null>(null);

  async function chooseImport(input: HTMLInputElement) {
    const chosen = input.files?.[0];
    input.value = '';
    if (!chosen) return;
    error = null;
    notice = null;
    let file: unknown = null;
    try {
      file = JSON.parse(await chosen.text());
    } catch {
      file = null;
    }
    const names = rosterNames(kind, file);
    if (names === null) {
      error = t(kind === 'drivers' ? 'roster.import_not_drivers' : 'roster.import_not_cars', {
        file: chosen.name,
      });
      return;
    }
    if (names.length === 0) {
      error = t(kind === 'drivers' ? 'roster.import_no_drivers' : 'roster.import_no_cars', {
        file: chosen.name,
      });
      return;
    }
    const clashes = rosterClashes(names, kind === 'drivers' ? drivers : cars);
    if (clashes.length === 0) {
      void runImport(file, []);
    } else {
      choices = allChoices(clashes, 'skip');
      pending = { file, clashes };
    }
  }

  async function runImport(file: unknown, clashes: Clash[]) {
    pending = null;
    let counts: ImportCounts | null = null;
    await change(async () => {
      counts = await api.importRoster(kind, file, replaceList(clashes, choices));
    });
    if (counts !== null) notice = importText(counts);
  }

  function importText(counts: ImportCounts): string {
    return t(kind === 'drivers' ? 'roster.imported_drivers' : 'roster.imported_cars', {
      created: counts.created,
      replaced: counts.replaced,
      skipped: counts.skipped,
    });
  }

  function nameTyped() {
    if (shortNameSuggested) driver.short_name = suggestShortName(driver.name) ?? '';
  }

  /** Fills the driver form with `existing` (`null`: a new driver). */
  function fillDriver(existing: Driver | null) {
    editingDriver = existing?.id ?? null;
    driver =
      existing === null
        ? emptyDriver()
        : {
            name: existing.name,
            short_name: existing.short_name,
            spoken_name: existing.spoken_name,
          };
    shortNameSuggested = existing === null;
  }

  async function saveDriver(event: SubmitEvent) {
    event.preventDefault();
    const input = { ...driver, spoken_name: driver.spoken_name?.trim() || null };
    const id = editingDriver;
    const saved = await change(() =>
      id === null ? api.createDriver(input) : api.updateDriver(id, input),
    );
    if (saved) onclose();
  }

  async function deleteDriver(existing: Driver) {
    if (
      !(await confirmDialog(t, t('roster.confirm_delete', { name: existing.name }), {
        confirm: t('action.delete'),
        danger: true,
      }))
    )
      return;
    void change(() => api.deleteDriver(existing.id));
  }

  /** The driver whose photo is being converted, if any. */
  let preparingPhoto = $state<number | null>(null);

  async function uploadPhoto(existing: Driver, input: HTMLInputElement) {
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    error = null;
    preparingPhoto = existing.id;
    let photo: Blob;
    try {
      photo = await preparePhoto(file);
    } catch (reason) {
      const problem = reason instanceof PhotoProblem ? reason.reason : 'convert_failed';
      error =
        problem === 'too_large'
          ? t('api_error.photo_too_large', { mib: MAX_PHOTO_BYTES / 1024 / 1024 })
          : problem === 'unsupported'
            ? t('api_error.unsupported_photo')
            : t('roster.photo_convert_failed');
      return;
    } finally {
      preparingPhoto = null;
    }
    void change(() => api.uploadPhoto(existing.id, photo));
  }

  /** Fills the car form with `existing` (`null`: a new car). */
  function fillCar(existing: Car | null) {
    editingCar = existing?.id ?? null;
    carTried = false;
    if (existing === null) {
      car = emptyCar();
    } else {
      const { id: _, ...input } = existing;
      car = input;
    }
  }

  /** Empty text fields mean "not set". */
  function cleanCar(input: CarInput): CarInput {
    const text = (value: string | null) => value?.trim() || null;
    return {
      name: input.name,
      maker: text(input.maker),
      model: text(input.model),
      scale: input.scale,
      class: text(input.class),
    };
  }

  async function saveCar(event: SubmitEvent) {
    event.preventDefault();
    carTried = true;
    // A scale that is not valid would go as `null` (NaN in JSON) and be lost.
    if (scaleProblem(car.scale)) return;
    const input = cleanCar(car);
    const id = editingCar;
    const saved = await change(() =>
      id === null ? api.createCar(input) : api.updateCar(id, input),
    );
    if (saved) onclose();
  }

  async function deleteCar(existing: Car) {
    if (
      !(await confirmDialog(t, t('roster.confirm_delete', { name: existing.name }), {
        confirm: t('action.delete'),
        danger: true,
      }))
    )
      return;
    void change(() => api.deleteCar(existing.id));
  }
</script>

{#if error}
  <p class="error" role="alert" class:over-editor={formOpen}>{error}</p>
{/if}
{#if notice}
  <p class="success" role="status" class:over-editor={formOpen}>{notice}</p>
{/if}

{#if pending}
  {@const waiting = pending}
  <ClashList
    items={waiting.clashes.map((clash) => ({ key: clash.key, label: clash.name }))}
    bind:choices
    {t}
    onconfirm={() => runImport(waiting.file, waiting.clashes)}
    oncancel={() => (pending = null)}
  />
{/if}

{#snippet tools()}
  <button class="primary" onclick={() => onopen({ kind: 'new' })}>
    <Plus />{t(kind === 'drivers' ? 'roster.new_driver' : 'roster.new_car')}
  </button>
  <a class="button" href={rosterExportUrl(kind, 'json')} download>
    <FileBraces />{t(kind === 'drivers' ? 'roster.export_json_photos' : 'roster.export_json')}
  </a>
  <a class="button" href={rosterExportUrl(kind, 'csv')} download>
    <FileSpreadsheet />{t('roster.export_csv')}
  </a>
  <label class="button">
    <Upload />{t('roster.import')}
    <input
      type="file"
      accept="application/json,.json"
      hidden
      onchange={(event) => chooseImport(event.currentTarget)}
    />
  </label>
{/snippet}

{#if !formOpen}
  <section class="list-page">
    <h2>{t(kind === 'drivers' ? 'roster.drivers' : 'roster.cars')}</h2>
    {#if kind === 'drivers'}
      <DataTable
        rows={drivers}
        columns={driverColumns}
        key={(row) => row.id}
        {t}
        label={t('roster.drivers')}
        empty={t('roster.no_drivers')}
        loading={!loaded && error === null}
        toolbar={tools}
        initialSort={{ column: 'name', direction: 'asc' }}
      >
        {#snippet cell(existing, column)}
          {#if column.id === 'photo'}
            {#if existing.photo}
              <img class="avatar" src={existing.photo} alt="" />
            {:else}
              <span class="avatar">{existing.short_name}</span>
            {/if}
          {:else if column.id === 'name'}
            <strong>{existing.name}</strong>
          {:else if column.id === 'short_name'}
            {existing.short_name}
          {:else if column.id === 'spoken_name'}
            {existing.spoken_name ?? ''}
          {:else}
            <div class="row-actions">
              <label
                class="button"
                class:icon-only={preparingPhoto !== existing.id}
                title={t('roster.photo_choose')}
              >
                <ImageUp />
                <span class:visually-hidden={preparingPhoto !== existing.id}>
                  {preparingPhoto === existing.id
                    ? t('roster.photo_preparing')
                    : t('roster.photo_choose')}
                </span>
                <input
                  type="file"
                  accept="image/jpeg,image/png,image/webp,image/heic,image/heif,.heic,.heif"
                  hidden
                  disabled={preparingPhoto !== null}
                  onchange={(event) => void uploadPhoto(existing, event.currentTarget)}
                />
              </label>
              {#if existing.photo}
                <IconButton
                  icon={ImageOff}
                  label={t('roster.photo_remove')}
                  onclick={() => change(() => api.deletePhoto(existing.id))}
                />
              {/if}
              <IconButton
                icon={Pencil}
                label={t('roster.edit')}
                onclick={() => onopen({ kind: 'edit', id: String(existing.id) })}
              />
              <IconButton
                icon={Trash}
                label={t('roster.delete')}
                onclick={() => deleteDriver(existing)}
              />
            </div>
          {/if}
        {/snippet}
      </DataTable>
    {:else}
      <DataTable
        rows={cars}
        columns={carColumns}
        key={(row) => row.id}
        {t}
        label={t('roster.cars')}
        empty={t('roster.no_cars')}
        loading={!loaded && error === null}
        toolbar={tools}
        initialSort={{ column: 'name', direction: 'asc' }}
      >
        {#snippet cell(existing, column)}
          {#if column.id === 'name'}
            <strong>{existing.name}</strong>
          {:else if column.id === 'maker'}
            {existing.maker ?? ''}
          {:else if column.id === 'model'}
            {existing.model ?? ''}
          {:else if column.id === 'scale'}
            {existing.scale === null ? '' : formatScale(existing.scale)}
          {:else if column.id === 'class'}
            {existing.class ?? ''}
          {:else}
            <div class="row-actions">
              <IconButton
                icon={Pencil}
                label={t('roster.edit')}
                onclick={() => onopen({ kind: 'edit', id: String(existing.id) })}
              />
              <IconButton
                icon={Trash}
                label={t('roster.delete')}
                onclick={() => deleteCar(existing)}
              />
            </div>
          {/if}
        {/snippet}
      </DataTable>
    {/if}
  </section>
{:else if kind === 'drivers'}
  <form class="panel editor form" onsubmit={saveDriver}>
    <div class="editor-head">
      <button type="button" onclick={onclose}><ArrowLeft />{t('table.back')}</button>
      <h2>{editingDriver === null ? t('roster.new_driver') : t('roster.edit_driver')}</h2>
    </div>
    <label>
      <span>{t('driver.name')}</span>
      <input bind:value={driver.name} oninput={nameTyped} required autocomplete="off" />
    </label>
    <label>
      <span>{t('driver.short_name')}</span>
      <input
        bind:value={driver.short_name}
        oninput={() => (shortNameSuggested = false)}
        required
        minlength="3"
        maxlength="3"
        autocomplete="off"
      />
    </label>
    <label>
      <span>{t('driver.spoken_name')}</span>
      <input
        value={driver.spoken_name ?? ''}
        oninput={(event) => (driver.spoken_name = event.currentTarget.value)}
        placeholder={t('driver.spoken_name_hint')}
        autocomplete="off"
      />
    </label>
    <div class="buttons">
      <button class="primary" type="submit"><Check />{t('action.save')}</button>
      <button type="button" onclick={onclose}><X />{t('action.cancel')}</button>
    </div>
  </form>
{:else}
  <form class="panel editor form" onsubmit={saveCar}>
    <div class="editor-head">
      <button type="button" onclick={onclose}><ArrowLeft />{t('table.back')}</button>
      <h2>{editingCar === null ? t('roster.new_car') : t('roster.edit_car')}</h2>
    </div>
    <label>
      <span>{t('car.name')}</span>
      <input bind:value={car.name} required autocomplete="off" />
    </label>
    <div class="pair">
      <label>
        <span>{t('car.maker')}</span>
        <ComboBox
          bind:value={() => car.maker ?? '', (value) => (car.maker = value)}
          id="car-maker"
          options={(query) => usedOptions(makers, query)}
          filters
          prose
          note={t('car.used_none')}
          listLabel={t('car.makers_used')}
          buttonLabel={t('car.makers_show')}
        />
      </label>
      <label>
        <span>{t('car.model')}</span>
        <ComboBox
          bind:value={() => car.model ?? '', (value) => (car.model = value)}
          id="car-model"
          options={(query) => usedOptions(carModels(cars, car.maker), query)}
          filters
          prose
          note={t('car.used_none')}
          listLabel={t('car.models_used')}
          buttonLabel={t('car.models_show')}
        />
      </label>
    </div>
    <div class="pair">
      <div class="combo-labelled">
        <label for="car-scale">{t('car.scale')}</label>
        <ScaleInput
          {t}
          id="car-scale"
          bind:value={car.scale}
          {cars}
          placeholder="1:32"
          checked={carTried}
        />
      </div>
      <label>
        <span>{t('car.class')}</span>
        <ComboBox
          bind:value={() => car.class ?? '', (value) => (car.class = value)}
          id="car-class"
          options={(query) => usedOptions(classes, query)}
          filters
          prose
          note={t('car.used_none')}
          listLabel={t('car.classes_used')}
          buttonLabel={t('car.classes_show')}
          placeholder="GT3"
        />
      </label>
    </div>
    <div class="buttons">
      <button class="primary" type="submit"><Check />{t('action.save')}</button>
      <button type="button" onclick={onclose}><X />{t('action.cancel')}</button>
    </div>
  </form>
{/if}

<style>
  .avatar {
    width: 40px;
    height: 40px;
    border-radius: 50%;
    object-fit: cover;
    display: grid;
    place-items: center;
    font-size: var(--text-sm);
    font-weight: 700;
    background: var(--bg);
    border: 1px solid var(--border);
  }
</style>
