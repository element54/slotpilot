<script lang="ts">
  import { limitParams, limits } from './lib/limits';
  import Avatar from './Avatar.svelte';
  import FilePicker from './FilePicker.svelte';
  import HelpTip from './HelpTip.svelte';
  import { untrack } from 'svelte';
  import { confirmDelete, confirmDialog } from './lib/confirm';
  import { deleteChoice } from './lib/deleteQuestion';
  import { withPickNames } from './lib/driverNames';
  import {
    asRegular,
    deleteEach,
    driverFilters,
    filterDrivers,
    nameList,
    type DriverFilter,
  } from './lib/guests';
  import { EARLIEST_BIRTH_DATE, latestBirthDate } from './lib/birthDate';
  import ClashList from './ClashList.svelte';
  import ComboBox from './ComboBox.svelte';
  import Connection from './Connection.svelte';
  import DataTable from './DataTable.svelte';
  import ScaleInput from './ScaleInput.svelte';
  import { formatScale, scaleProblem } from './lib/scale';
  import { carClasses, carMakers, carModels, matchingValues } from './lib/carChoice';
  import type { ComboOption } from './lib/combo';
  import {
    ApiError,
    rosterExportUrl,
    type Api,
    type Car,
    type CarInput,
    type Driver,
    type DriverImportEntry,
    type DriverInput,
    type ImportCounts,
    failureText,
  } from './lib/api';
  import { formatDate } from './lib/format';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { suggestShortName } from './lib/lanes';
  import type { Editor } from './lib/menu';
  import { EditorFill, ListPage } from './lib/listPage.svelte';
  import {
    allChoices,
    carNames,
    driverClashes,
    firstChoices,
    importDecisions,
    replaceList,
    rosterClashes,
    takenDrivers,
    type Clash,
    type ClashChoice,
    type DriverClash,
    type RosterKind,
  } from './lib/transfer';
  import type { Column } from './lib/table';
  import { applyImageChange, keepImage, shownImage, type ImageChange } from './lib/imageChange';
  import IconButton from './IconButton.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import { statisticsUrl } from './lib/statistics';
  import ChartColumn from '@lucide/svelte/icons/chart-column';
  import ImageUpload from './ImageUpload.svelte';
  import EditorPanel from './EditorPanel.svelte';
  import Notice from './Notice.svelte';
  import { EditorForm } from './lib/editorForm.svelte';
  import FileBraces from '@lucide/svelte/icons/file-braces';
  import FileSpreadsheet from '@lucide/svelte/icons/file-spreadsheet';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import Upload from '@lucide/svelte/icons/upload';
  import UserCheck from '@lucide/svelte/icons/user-check';

  interface Props {
    /** Whether the page shows the drivers or the cars. */
    kind: RosterKind;
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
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

  let { kind, api, t, language, editor, onopen, onclose, onloginchange }: Props = $props();

  let drivers = $state<Driver[]>([]);
  let cars = $state<Car[]>([]);

  const emptyDriver = (): DriverInput => ({
    first_name: '',
    last_name: null,
    short_name: '',
    spoken_name: null,
    birth_date: null,
  });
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
  /** The driver's winner melody as saved, and what the form changes about
   * it (sent when the driver is saved). */
  let savedMelody = $state<string | null>(null);
  let melody = $state<ImageChange>(keepImage);

  /** Changes the driver form's melody, letting go of a chosen one's address. */
  function changeMelody(next: ImageChange) {
    const before = untrack(() => melody);
    if (before.kind === 'new') URL.revokeObjectURL(before.url);
    melody = next;
  }

  $effect(() => () => changeMelody(keepImage));

  let editingCar = $state<number | null>(null);
  let car = $state<CarInput>(emptyCar());
  /** The car's image as saved, and what the form changes about it (sent
   * when the car is saved). */
  let savedCarImage = $state<string | null>(null);
  let carImage = $state<ImageChange>(keepImage);
  /** Whether the car's image is being prepared, so the car waits for it. */
  let preparingCarImage = $state(false);

  /** Changes the car form's image, letting go of a chosen one's address. */
  function changeCarImage(next: ImageChange) {
    // Not a dependency of the effect that fills the form.
    const before = untrack(() => carImage);
    if (before.kind === 'new') URL.revokeObjectURL(before.url);
    carImage = next;
  }

  $effect(() => () => changeCarImage(keepImage));
  /** The form as filled, to ask before its changes are lost. */
  const form = new EditorForm(() => (kind === 'drivers' ? [driver, melody] : [car, carImage]));

  /** Whether saving the car was tried, so its scale's problem shows. */
  let carTried = $state(false);

  /** What the car form suggests for maker and class: the values the cars
   * already use (the models follow the maker typed, in the field). */
  const makers = $derived(carMakers(cars));
  const classes = $derived(carClasses(cars));
  const usedOptions = (values: string[], query: string): ComboOption[] =>
    matchingValues(values, query).map((value) => ({ value, text: value }));

  const editors = new EditorFill({
    form,
    unknown: () => {
      lists.error = t('table.not_found');
      onclose();
    },
  });
  /** Whether the form shows instead of the table. */
  const formOpen = $derived(editor !== null && editors.ready);

  $effect(() => {
    editors.follow(editor, lists.loaded, (shown) => {
      if (shown.kind === 'new') {
        if (kind === 'drivers') fillDriver(null);
        else fillCar(null);
        return true;
      }
      const found =
        kind === 'drivers'
          ? drivers.find((row) => String(row.id) === shown.id)
          : cars.find((row) => String(row.id) === shown.id);
      if (found === undefined || shown.kind !== 'edit') return false;
      if ('short_name' in found) fillDriver(found);
      else fillCar(found);
      return true;
    });
  });

  const bornOn = (row: Driver) =>
    row.birth_date === null ? '' : formatDate(row.birth_date, language);

  /** Which drivers the table shows. */
  let filter = $state<DriverFilter>('all');
  const shownDrivers = $derived(filterDrivers(drivers, filter));
  /** When each driver last drove, only read for the guests' table; `null`
   * until it is. */
  let lastDriven = $state<Map<number, string> | null>(null);
  const lastDrove = (row: Driver) => lastDriven?.get(row.id) ?? null;
  const lastDroveText = (row: Driver) => {
    if (lastDriven === null) return '';
    const when = lastDrove(row);
    return when === null ? t('guest.never') : formatDate(when, language);
  };

  /** The ids of the guests ticked to be deleted. */
  let ticked = $state<number[]>([]);
  const chosen = $derived(
    withPickNames(drivers).filter((row) => row.guest && ticked.includes(row.id)),
  );
  let deleting = $state(false);

  function tick(ids: readonly number[], on: boolean) {
    const others = ticked.filter((id) => !ids.includes(id));
    ticked = on ? [...others, ...ids] : others;
  }

  function show(next: DriverFilter) {
    filter = next;
    ticked = [];
    if (next === 'guests') void lists.refresh();
  }

  async function deleteChosen() {
    const guests = chosen;
    const names = guests.map((guest) => guest.name);
    const yes = await confirmDialog(t, t('guest.delete_question', { count: guests.length }), {
      ...deleteChoice(t),
      detail: t('guest.delete_detail', { names: nameList(names, t) }),
    });
    if (!yes || deleting) return;
    deleting = true;
    let result: Awaited<ReturnType<typeof deleteEach>> | null = null;
    await lists.change(async () => {
      result = await deleteEach(guests, (id) => api.deleteDriver(id));
    });
    deleting = false;
    const { gone, left, reason } = result ?? { gone: 0, left: names, reason: null };
    const deleted = t('guest.deleted', { count: gone });
    if (left.length === 0) {
      lists.notice = deleted;
      return;
    }
    lists.error = t('guest.not_deleted', {
      deleted,
      names: nameList(left, t),
      reason: reason === null ? '' : failed(reason),
    }).trim();
  }

  async function makeRegular(existing: Driver) {
    const done = await lists.change(() => api.updateDriver(existing.id, asRegular(existing)));
    if (done) lists.notice = t('guest.made_regular', { name: existing.name });
  }

  const driverColumns = $derived<Column<Driver>[]>([
    ...(filter === 'guests' ? [{ id: 'tick', label: '' }] : []),
    { id: 'photo', label: '' },
    {
      id: 'first_name',
      label: t('driver.first_name'),
      sort: (row) => row.name,
      text: (row) => row.first_name,
    },
    {
      id: 'last_name',
      label: t('driver.last_name'),
      sort: (row) => (row.last_name === null ? null : `${row.last_name} ${row.first_name}`),
      text: (row) => row.last_name ?? '',
    },
    { id: 'short_name', label: t('roster.short_name'), sort: (row) => row.short_name },
    { id: 'spoken_name', label: t('driver.spoken_name'), sort: (row) => row.spoken_name },
    {
      id: 'birth_date',
      label: t('driver.birth_date'),
      sort: (row) => row.birth_date,
      text: (row) => bornOn(row),
    },
    ...(filter === 'guests'
      ? [
          {
            id: 'last_driven',
            label: t('guest.last_driven'),
            // Who never drove comes before the first who did.
            sort: (row: Driver) => lastDrove(row) ?? '',
            text: lastDroveText,
          },
        ]
      : []),
    { id: 'actions', label: '' },
  ]);

  const carColumns = $derived<Column<Car>[]>([
    { id: 'photo', label: '' },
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

  /** The lists as the service has them, what went wrong and what an
   * import did. */
  const lists = new ListPage(async () => {
    const guests = kind === 'drivers' && filter === 'guests';
    const [known, saved, driven] = await Promise.all([
      api.drivers(),
      api.cars(),
      guests ? api.lastDriven() : null,
    ]);
    [drivers, cars] = [known, saved];
    if (driven) lastDriven = new Map(driven.map((last) => [last.driver, last.started_at]));
  }, failed);

  void lists.change();

  /** A cars or drivers file waiting for the clash choices. */
  let pending = $state<{ file: unknown; clashes: Clash[]; drivers: DriverClash[] } | null>(null);
  let choices = $state<Record<string, ClashChoice | undefined>>({});

  /** What the list of clashes shows: cars by name, drivers with the birth
   * dates and, where it is open who they are, everyone they may be. */
  const clashItems = $derived.by(() => {
    const waiting = pending;
    if (waiting === null) return [];
    return [
      ...waiting.clashes.map((clash) => ({ key: clash.key, label: clash.name })),
      ...waiting.drivers.map(({ key, entry }) => ({
        key,
        label: `${entry.name} (${entry.short_name})`,
        detail: entry.birth_date === null ? t('clash.no_birth_date') : bornText(entry),
        ...(entry.match === 'open'
          ? {
              options: [
                ...entry.drivers.map((known) => ({
                  value: `driver:${known.id}` as const,
                  label: t('clash.is_driver', {
                    name: `${known.name} (${known.short_name})`,
                    born:
                      known.birth_date === null ? t('clash.without_birth_date') : bornText(known),
                  }),
                  disabled: takenDrivers(waiting.drivers, choices, key).includes(known.id),
                })),
                { value: 'create' as const, label: t('clash.new_driver') },
              ],
            }
          : {}),
      })),
    ];
  });

  const bornText = (driver: { birth_date: string | null }) =>
    t('clash.born', { date: formatDate(driver.birth_date ?? '', language) });

  async function chooseImport(chosen: File) {
    lists.error = null;
    lists.notice = null;
    pending = null;
    let file: unknown = null;
    try {
      file = JSON.parse(await chosen.text());
    } catch {
      file = null;
    }
    const refuse = (problem: 'not' | 'no') => {
      lists.error = t(`roster.import_${problem}_${kind}`, { file: chosen.name });
    };
    let clashes: Clash[] = [];
    let known: DriverClash[] = [];
    if (kind === 'drivers') {
      let entries: DriverImportEntry[];
      try {
        entries = file === null ? [] : await api.previewDriversImport(file);
      } catch (problem) {
        if (problem instanceof ApiError && problem.code === 'invalid_roster') refuse('not');
        else lists.error = failed(problem);
        return;
      }
      if (entries.length === 0) return refuse(file === null ? 'not' : 'no');
      known = driverClashes(entries);
      choices = firstChoices(known);
    } else {
      const names = carNames(file);
      if (names === null || names.length === 0) return refuse(names === null ? 'not' : 'no');
      clashes = rosterClashes(names, cars);
      choices = allChoices(clashes, 'skip');
    }
    const waiting = { file, clashes, drivers: known };
    if (clashes.length + known.length === 0) void runImport(waiting);
    else pending = waiting;
  }

  /** Imports; the choices stay on the page if that fails. */
  async function runImport(waiting: NonNullable<typeof pending>) {
    let counts: ImportCounts | null = null;
    await lists.change(async () => {
      counts =
        kind === 'drivers'
          ? await api.importDrivers(waiting.file, importDecisions(waiting.drivers, choices))
          : await api.importCars(waiting.file, replaceList(waiting.clashes, choices));
    });
    if (counts === null) return;
    pending = null;
    lists.notice = importText(counts);
  }

  function importText(counts: ImportCounts): string {
    return t(kind === 'drivers' ? 'roster.imported_drivers' : 'roster.imported_cars', {
      created: counts.created,
      replaced: counts.replaced,
      skipped: counts.skipped,
    });
  }

  function nameTyped() {
    if (!shortNameSuggested) return;
    const name = `${driver.first_name} ${driver.last_name ?? ''}`;
    driver.short_name = suggestShortName(name) ?? '';
  }

  /** Fills the driver form with `existing` (`null`: a new driver). */
  function fillDriver(existing: Driver | null) {
    editingDriver = existing?.id ?? null;
    savedMelody = existing?.melody ?? null;
    changeMelody(keepImage);
    driver =
      existing === null
        ? emptyDriver()
        : {
            first_name: existing.first_name,
            last_name: existing.last_name,
            short_name: existing.short_name,
            spoken_name: existing.spoken_name,
            birth_date: existing.birth_date,
          };
    shortNameSuggested = existing === null;
  }

  async function saveDriver(): Promise<boolean> {
    const input = {
      ...driver,
      last_name: driver.last_name?.trim() || null,
      spoken_name: driver.spoken_name?.trim() || null,
      birth_date: driver.birth_date || null,
    };
    const id = editingDriver;
    const sound = melody;
    const hadMelody = savedMelody !== null;
    return lists.change(async () => {
      const stored =
        id === null ? await api.createDriver(input) : await api.updateDriver(id, input);
      // A new driver keeps their id from here on, so saving again changes them.
      editingDriver = stored.id;
      await applyImageChange(sound, hadMelody, {
        upload: (blob) => api.uploadMelody(stored.id, blob),
        remove: () => api.deleteMelody(stored.id),
      });
    });
  }

  async function deleteDriver(existing: Driver) {
    if (!(await confirmDelete(t, existing.name))) return;
    void lists.change(() => api.deleteDriver(existing.id));
  }

  /** Whether a photo is being prepared, so no other may be chosen meanwhile. */
  let preparingPhoto = $state(false);

  /** Fills the car form with `existing` (`null`: a new car). */
  function fillCar(existing: Car | null) {
    editingCar = existing?.id ?? null;
    carTried = false;
    savedCarImage = existing?.photo ?? null;
    changeCarImage(keepImage);
    car =
      existing === null
        ? emptyCar()
        : {
            name: existing.name,
            maker: existing.maker,
            model: existing.model,
            scale: existing.scale,
            class: existing.class,
          };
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

  async function saveCar(): Promise<boolean> {
    carTried = true;
    // A scale that is not valid would go as `null` (NaN in JSON) and be lost.
    if (scaleProblem(car.scale)) return false;
    if (preparingCarImage) return false;
    const input = cleanCar(car);
    const id = editingCar;
    const image = carImage;
    const hadImage = savedCarImage !== null;
    return lists.change(async () => {
      const stored = id === null ? await api.createCar(input) : await api.updateCar(id, input);
      // A new car keeps its id from here on, so saving again changes it.
      editingCar = stored.id;
      await applyImageChange(image, hadImage, {
        upload: (blob) => api.uploadCarPhoto(stored.id, blob),
        remove: () => api.deleteCarPhoto(stored.id),
      });
    });
  }

  async function deleteCar(existing: Car) {
    if (!(await confirmDelete(t, existing.name))) return;
    void lists.change(() => api.deleteCar(existing.id));
  }
</script>

<Notice notice={lists.message} overEditor={formOpen} />

{#if pending}
  {@const waiting = pending}
  <ClashList
    items={clashItems}
    bind:choices
    {t}
    onconfirm={() => runImport(waiting)}
    oncancel={() => (pending = null)}
  />
{/if}

{#snippet driverFilter(shown: readonly Driver[])}
  <select
    value={filter}
    aria-label={t('guest.filter')}
    onchange={(event) => show(event.currentTarget.value as DriverFilter)}
  >
    {#each driverFilters as choice (choice)}
      <option value={choice}>{t(`guest.filter.${choice}`)}</option>
    {/each}
  </select>
  {#if filter === 'guests'}
    {@const ids = shown.map((row) => row.id)}
    <label class="check">
      <input
        type="checkbox"
        checked={ids.length > 0 && ids.every((id) => ticked.includes(id))}
        disabled={ids.length === 0}
        onchange={(event) => tick(ids, event.currentTarget.checked)}
      />{t('guest.select_all')}
    </label>
    <button class="danger" disabled={chosen.length === 0 || deleting} onclick={deleteChosen}>
      <Trash2 />{t('guest.delete', { count: chosen.length })}
    </button>
  {/if}
{/snippet}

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
  <FilePicker
    label={t('roster.import')}
    icon={Upload}
    accept="application/json,.json"
    onpick={(files) => void chooseImport(files[0])}
  />
{/snippet}

{#if !formOpen}
  <section class="list-page">
    <h2>{t(kind === 'drivers' ? 'roster.drivers' : 'roster.cars')}</h2>
    {#if kind === 'drivers'}
      <DataTable
        rows={shownDrivers}
        columns={driverColumns}
        key={(row) => row.id}
        {t}
        label={t('roster.drivers')}
        empty={t(
          drivers.length === 0 || filter === 'all'
            ? 'roster.no_drivers'
            : filter === 'guests'
              ? 'guest.none'
              : 'guest.no_regular',
        )}
        loading={!lists.loaded && lists.error === null}
        filter={driverFilter}
        toolbar={tools}
        initialSort={{ column: 'first_name', direction: 'asc' }}
        rowOpen={(existing) => onopen({ kind: 'edit', id: String(existing.id) })}
      >
        {#snippet cell(existing, column)}
          {#if column.id === 'tick'}
            <input
              type="checkbox"
              aria-label={t('guest.select', { name: existing.name })}
              checked={ticked.includes(existing.id)}
              onchange={(event) => tick([existing.id], event.currentTarget.checked)}
            />
          {:else if column.id === 'last_driven'}
            {lastDroveText(existing)}
          {:else if column.id === 'photo'}
            <Avatar driver={existing} />
          {:else if column.id === 'first_name'}
            <strong>{existing.first_name}</strong>
            {#if existing.guest && filter !== 'guests'}
              <span class="tag">{t('guest.mark')}</span>
            {/if}
          {:else if column.id === 'last_name'}
            <strong>{existing.last_name ?? ''}</strong>
          {:else if column.id === 'short_name'}
            {existing.short_name}
          {:else if column.id === 'spoken_name'}
            {existing.spoken_name ?? ''}
          {:else if column.id === 'birth_date'}
            {bornOn(existing)}
          {:else}
            <div class="row-actions">
              <ImageUpload
                {t}
                compact
                image={existing.photo}
                chooseLabel={t('roster.photo_choose')}
                removeLabel={t('roster.photo_remove')}
                disabled={preparingPhoto}
                onbusy={(busy) => (preparingPhoto = busy)}
                onerror={(text) => (lists.error = text)}
                onpick={(photo) => void lists.change(() => api.uploadPhoto(existing.id, photo))}
                onremove={() => lists.change(() => api.deletePhoto(existing.id))}
              />
              {#if existing.guest}
                <IconButton
                  icon={UserCheck}
                  label={t('guest.make_regular')}
                  onclick={() => makeRegular(existing)}
                />
              {/if}
              <a
                class="button icon-only"
                href={statisticsUrl('driver', existing.id)}
                title={t('statistics.open')}
                aria-label={t('statistics.open')}
              >
                <ChartColumn />
              </a>
              <IconButton
                icon={Pencil}
                label={t('roster.edit')}
                onclick={() => onopen({ kind: 'edit', id: String(existing.id) })}
              />
              <DeleteButton label={t('roster.delete')} onclick={() => deleteDriver(existing)} />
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
        loading={!lists.loaded && lists.error === null}
        toolbar={tools}
        initialSort={{ column: 'name', direction: 'asc' }}
        rowOpen={(existing) => onopen({ kind: 'edit', id: String(existing.id) })}
      >
        {#snippet cell(existing, column)}
          {#if column.id === 'photo'}
            {#if existing.photo}
              <img class="thumb" src={existing.photo} alt="" />
            {/if}
          {:else if column.id === 'name'}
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
              <a
                class="button icon-only"
                href={statisticsUrl('car', existing.id)}
                title={t('statistics.open')}
                aria-label={t('statistics.open')}
              >
                <ChartColumn />
              </a>
              <IconButton
                icon={Pencil}
                label={t('roster.edit')}
                onclick={() => onopen({ kind: 'edit', id: String(existing.id) })}
              />
              <DeleteButton label={t('roster.delete')} onclick={() => deleteCar(existing)} />
            </div>
          {/if}
        {/snippet}
      </DataTable>
    {/if}
  </section>
{:else if kind === 'drivers'}
  <EditorPanel
    {t}
    title={editingDriver === null ? t('roster.new_driver') : t('roster.edit_driver')}
    {form}
    onsave={saveDriver}
    onback={onclose}
  >
    <label>
      <span>{t('driver.first_name')}</span>
      <input bind:value={driver.first_name} oninput={nameTyped} required autocomplete="off" />
    </label>
    <label>
      <span>{t('driver.last_name')}</span>
      <input
        value={driver.last_name ?? ''}
        oninput={(event) => {
          driver.last_name = event.currentTarget.value;
          nameTyped();
        }}
        placeholder={t('driver.last_name_hint')}
        autocomplete="off"
      />
    </label>
    <label>
      <span>{t('driver.short_name', limitParams)}</span>
      <input
        bind:value={driver.short_name}
        oninput={() => (shortNameSuggested = false)}
        required
        minlength={limits.short_name_chars}
        maxlength={limits.short_name_chars}
        autocomplete="off"
      />
    </label>
    <label>
      <span>{t('driver.spoken_name')}</span>
      <input
        value={driver.spoken_name ?? ''}
        oninput={(event) => (driver.spoken_name = event.currentTarget.value)}
        placeholder={t('driver.spoken_name_driver_hint')}
        autocomplete="off"
      />
    </label>
    <div class="labelled">
      <span class="with-help">
        <label for="driver-birth-date">{t('driver.birth_date')}</label>
        <HelpTip {t} topic={t('driver.birth_date')} text={t('driver.birth_date_help')} />
      </span>
      <input
        id="driver-birth-date"
        type="date"
        min={EARLIEST_BIRTH_DATE}
        max={latestBirthDate()}
        value={driver.birth_date ?? ''}
        oninput={(event) => (driver.birth_date = event.currentTarget.value || null)}
      />
    </div>
    <fieldset class="plain">
      <legend>{t('melody.title')}<HelpTip {t} text={t('melody.hint', limitParams)} /></legend>
      <ImageUpload
        {t}
        kind="audio"
        image={shownImage(savedMelody, melody)}
        fallback={t('melody.none')}
        chooseLabel={t('melody.choose')}
        removeLabel={t('melody.remove')}
        onerror={(text) => (lists.error = text)}
        onpick={(sound) =>
          changeMelody({ kind: 'new', image: sound, url: URL.createObjectURL(sound) })}
        onremove={() => changeMelody({ kind: 'remove' })}
      />
    </fieldset>
    <Connection
      {t}
      of={drivers.find((one) => one.id === editingDriver)}
      onrelease={(id) => lists.change(() => api.disconnectDriver(id))}
    />
  </EditorPanel>
{:else}
  <EditorPanel
    {t}
    title={editingCar === null ? t('roster.new_car') : t('roster.edit_car')}
    {form}
    onsave={saveCar}
    onback={onclose}
    saveDisabled={preparingCarImage}
  >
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
    <fieldset class="plain">
      <legend>{t('car.image')}</legend>
      <ImageUpload
        {t}
        image={shownImage(savedCarImage, carImage)}
        fallback={t('car.image_none')}
        chooseLabel={t('car.image_choose')}
        removeLabel={t('car.image_remove')}
        onbusy={(busy) => (preparingCarImage = busy)}
        onerror={(text) => (lists.error = text)}
        onpick={(image) => changeCarImage({ kind: 'new', image, url: URL.createObjectURL(image) })}
        onremove={() => changeCarImage({ kind: 'remove' })}
      />
    </fieldset>
    <Connection
      {t}
      of={cars.find((one) => one.id === editingCar)}
      onrelease={(id) => lists.change(() => api.disconnectCar(id))}
    />
  </EditorPanel>
{/if}
