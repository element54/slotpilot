<script lang="ts">
  import { shownName, withPickNames } from './lib/driverNames';
  import { filterDrivers } from './lib/guests';
  import { limits } from './lib/limits';
  // Race series: a list of the open ones and those closed, a form to
  // create or change one (kind, points scheme from a template, bonuses,
  // dropped results, tie-break), and a page per series with its table
  // (rounds as columns, dropped results struck through, each round linking
  // to its result), the calendar of its rounds, the exports, the
  // certificates and the import of a result of another installation.
  // Everyone reads; race control and administrators change.
  import FilePicker from './FilePicker.svelte';
  import HelpTip from './HelpTip.svelte';

  import {
    seriesExportUrl,
    failureText,
    type Api,
    type ImportPreview,
    type PointsScheme,
    type PointsSchemes,
    type Role,
    type Series,
    type SeriesDetail,
    type SeriesInput,
    type SeriesRound,
    type SeriesRoundInput,
  } from './lib/api';
  import { confirmDelete } from './lib/confirm';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { pageUrl, type Editor } from './lib/menu';
  import { EditorFill, ListPage } from './lib/listPage.svelte';
  import { can } from './lib/permissions';
  import type { Profile } from './lib/profiles';
  import type { TrackFile } from './lib/profiles';
  import { formatDate, formatMonth, formatWhen } from './lib/format';
  import {
    cellText,
    pointsFromText,
    pointsText,
    roundLabel,
    roundsByMonth,
    seriesGroups,
  } from './lib/series';
  import { seriesCertificatesOf, seriesPodiumIndices, seriesTexts } from './lib/certificates';
  import type { Column } from './lib/table';
  import { withName } from './lib/results';
  import type { CertificateTexts } from './lib/api';
  import CertificatePrint from './CertificatePrint.svelte';
  import PrintHeader from './PrintHeader.svelte';
  import { appearance } from './lib/appearance/state.svelte';
  import { loadPrintSettings, printTrackLogo, printoutLogos } from './lib/printLogo';
  import type { PrintSettings } from './lib/api';
  import DataTable from './DataTable.svelte';
  import IconButton from './IconButton.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import EditorPanel from './EditorPanel.svelte';
  import Notice from './Notice.svelte';
  import { EditorForm } from './lib/editorForm.svelte';
  import Award from '@lucide/svelte/icons/award';
  import Check from '@lucide/svelte/icons/check';
  import Eye from '@lucide/svelte/icons/eye';
  import FileBraces from '@lucide/svelte/icons/file-braces';
  import FileSpreadsheet from '@lucide/svelte/icons/file-spreadsheet';
  import Lock from '@lucide/svelte/icons/lock';
  import LockOpen from '@lucide/svelte/icons/lock-open';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import Printer from '@lucide/svelte/icons/printer';
  import Trash from '@lucide/svelte/icons/trash';
  import Upload from '@lucide/svelte/icons/upload';
  import X from '@lucide/svelte/icons/x';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    role: Role | null;
    editor: Editor | null;
    onopen: (editor: Editor) => void;
    onclose: () => void;
    onloginchange: () => void;
  }

  let { api, t, language, role, editor, onopen, onclose, onloginchange }: Props = $props();

  const mayEdit = $derived(can(role, 'manage_series'));

  let list = $state<Series[]>([]);
  let schemes = $state<PointsSchemes>({ builtin: [], saved: [] });
  let tracks = $state<Profile<TrackFile>[]>([]);

  /** The series shown (`view`, `certificates`) with its table. */
  let detail = $state<SeriesDetail | null>(null);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  /** The id of the series the editor names, if any. */
  const shownId = $derived(editor !== null && editor.kind !== 'new' ? Number(editor.id) : null);

  async function reload() {
    [list, schemes] = await Promise.all([api.seriesList(), api.pointsSchemes()]);
    // A series not in the list is unknown: its editor closes (EditorFill).
    if (shownId !== null && editor?.kind !== 'edit' && list.some((one) => one.id === shownId)) {
      detail = await api.series(shownId);
    }
  }

  /** Everything as the service has it, and what went wrong. */
  const lists = new ListPage(reload, failed);

  /** Where the logos of printouts are served (the chosen track profile's
   * too), read again whenever another one shows; `null` while not known. */
  let printSettings = $state<PrintSettings | null>(null);
  $effect(() => {
    if (shownId === null) return;
    void loadPrintSettings(api).then((settings) => (printSettings = settings));
  });

  // The lists, and the series shown, whenever another part of the page
  // shows; what the page said stays (an unknown series closes its editor
  // with an error).
  $effect(() => {
    void shownId;
    void editor?.kind;
    detail = null;
    void lists.refresh();
  });

  $effect(() => {
    if (!mayEdit) return;
    api.tracks().then(
      (found) => (tracks = found),
      () => (tracks = []),
    );
  });

  const trackName = (id: string | null) =>
    id === null ? '' : (tracks.find((track) => track.id === id)?.profile.name ?? id);

  // ---- the list ----

  const groups = $derived(seriesGroups(list));
  const columns = $derived<Column<Series>[]>([
    { id: 'name', label: t('series.name'), sort: (row) => row.name },
    { id: 'kind', label: t('series.kind'), text: (row) => t(`series.kind.${row.kind}`) },
    {
      id: 'rounds',
      label: t('series.rounds'),
      numeric: true,
      text: (row) =>
        t('series.rounds_driven', {
          driven: row.rounds.filter((round) => round.race !== null).length,
          planned: row.rounds.length,
        }),
    },
    { id: 'actions', label: '' },
  ]);

  async function remove(series: Series) {
    if (!(await confirmDelete(t, series.name, t('series.delete_consequence')))) return;
    if (await lists.change(() => api.deleteSeries(series.id))) onclose();
  }

  // ---- the form ----

  const emptyInput = (): SeriesInput => ({
    name: '',
    kind: 'drivers',
    scheme: { points: [25, 18, 15, 12, 10, 8, 6, 4, 2, 1], linear: false },
    drop_results: 0,
    tie_break: 'places',
  });

  let input = $state<SeriesInput>(emptyInput());
  let pointsTyped = $state('');
  let templateName = $state('');
  /** The form as filled, to ask before its changes are lost. */
  const form = new EditorForm(() => [input, pointsTyped]);
  /** The series just saved, opened after saving. */
  let savedId: number | null = null;
  const formOpen = $derived(
    editor !== null && (editor.kind === 'new' || editor.kind === 'edit') && mayEdit,
  );
  const editors = new EditorFill({
    form,
    unknown: () => {
      lists.error = t('table.not_found');
      onclose();
    },
  });

  $effect(() => {
    editors.follow(editor, lists.loaded, (shown) => {
      if (shown.kind === 'new') {
        fill(null);
      } else if (shown.kind === 'edit') {
        const found = list.find((series) => String(series.id) === shown.id);
        if (found === undefined) return false;
        fill(found);
      } else {
        return list.some((series) => String(series.id) === shown.id);
      }
      return true;
    });
  });

  function fill(existing: Series | null) {
    input =
      existing === null
        ? emptyInput()
        : {
            name: existing.name,
            kind: existing.kind,
            scheme: { ...existing.scheme },
            drop_results: existing.drop_results,
            tie_break: existing.tie_break,
          };
    pointsTyped = pointsText(input.scheme.points ?? []);
  }

  /** Copies a points scheme into the form, as a series takes its own copy. */
  function useScheme(scheme: PointsScheme) {
    input.scheme = { ...scheme };
    pointsTyped = pointsText(scheme.points ?? []);
  }

  function chooseTemplate(value: string) {
    const [kind, key] = value.split(':');
    const scheme =
      kind === 'builtin'
        ? schemes.builtin.find((each) => each.name === key)?.scheme
        : schemes.saved.find((each) => String(each.id) === key)?.scheme;
    if (scheme) useScheme(scheme);
  }

  const typedPoints = $derived(pointsFromText(pointsTyped));

  async function save(): Promise<boolean> {
    if (typedPoints === null) {
      lists.error = t('series.points_invalid');
      return false;
    }
    const body: SeriesInput = { ...input, scheme: { ...input.scheme, points: typedPoints } };
    const id = editor?.kind === 'edit' ? Number(editor.id) : null;
    let saved: Series | null = null;
    const ok = await lists.change(async () => {
      saved = id === null ? await api.createSeries(body) : await api.updateSeries(id, body);
    });
    if (!ok || saved === null) return false;
    savedId = (saved as Series).id;
    return true;
  }

  async function saveTemplate() {
    if (typedPoints === null) {
      lists.error = t('series.points_invalid');
      return;
    }
    const name = templateName.trim();
    if (name === '') return;
    const scheme = { ...input.scheme, points: typedPoints };
    if (await lists.change(() => api.createPointsScheme(name, scheme))) templateName = '';
  }

  async function removeTemplate(id: number, name: string) {
    if (!(await confirmDelete(t, name, t('series.delete_scheme_consequence')))) return;
    void lists.change(() => api.deletePointsScheme(id));
  }

  // ---- a series' page ----

  const shown = $derived(detail?.series ?? null);
  const editable = $derived(mayEdit && shown !== null && !shown.closed);
  const resultOf = (id: number | null) =>
    id === null ? null : (detail?.results.find((result) => result.id === id) ?? null);
  const resultHref = (id: number) => pageUrl('results', { kind: 'view', id: String(id) });

  const emptyRound = (): SeriesRoundInput => ({ name: '', date: null, track: null });
  let newRound = $state<SeriesRoundInput>(emptyRound());
  /** The round being changed in the calendar, and its values. */
  let editingRound = $state<number | null>(null);
  let roundInput = $state<SeriesRoundInput>(emptyRound());

  const roundBody = (round: SeriesRoundInput): SeriesRoundInput => ({
    name: round.name?.trim() ?? '',
    date: round.date || null,
    track: round.track || null,
  });

  async function addRound(event: SubmitEvent) {
    event.preventDefault();
    if (!shown) return;
    const id = shown.id;
    const body = roundBody(newRound);
    if (await lists.change(() => api.addSeriesRound(id, body))) newRound = emptyRound();
  }

  function editRound(round: SeriesRound) {
    editingRound = round.id;
    roundInput = { name: round.name, date: round.date, track: round.track };
  }

  async function saveRound(event: SubmitEvent) {
    event.preventDefault();
    if (!shown || editingRound === null) return;
    const [id, round, body] = [shown.id, editingRound, roundBody(roundInput)];
    if (await lists.change(() => api.updateSeriesRound(id, round, body))) editingRound = null;
  }

  async function removeRound(round: SeriesRound, index: number) {
    if (!shown) return;
    const id = shown.id;
    const name = roundLabel(round, index, t);
    if (!(await confirmDelete(t, name, t('series.delete_round_consequence')))) return;
    void lists.change(() => api.deleteSeriesRound(id, round.id));
  }

  function unassign(result: number) {
    if (!shown) return;
    const id = shown.id;
    void lists.change(() => api.unassignFromSeries(id, result));
  }

  function setClosed(closed: boolean) {
    if (!shown) return;
    const id = shown.id;
    void lists.change(() => api.closeSeries(id, closed));
  }

  // ---- importing a result of another installation ----

  let importFile = $state<unknown>(null);
  let preview = $state<ImportPreview | null>(null);
  /** Who each driver of the file is here: a driver's id, or `''` for a new
   * driver; `UNDECIDED` where several may be meant until one is chosen. */
  const UNDECIDED = 'undecided';
  let importDrivers = $state<Record<number, string>>({});
  let importRound = $state('');
  let localDrivers = $state<{ id: number; name: string; guest: boolean }[]>([]);
  /** Them as the lists show them: the regular ones, then the guests. */
  const localGroups = $derived(
    (
      [
        [t('roster.drivers'), filterDrivers(localDrivers, 'regular')],
        [t('guest.group'), filterDrivers(localDrivers, 'guests')],
      ] as const
    ).filter(([, drivers]) => drivers.length > 0),
  );

  async function pickImport(file: File) {
    if (!shown) return;
    const id = shown.id;
    lists.error = null;
    try {
      const parsed: unknown = JSON.parse(await file.text());
      const [found, drivers] = await Promise.all([
        api.previewSeriesImport(id, parsed),
        api.drivers(),
      ]);
      importFile = parsed;
      preview = found;
      localDrivers = withPickNames(drivers);
      importDrivers = Object.fromEntries(
        found.drivers.map((driver) => [
          driver.key,
          driver.driver !== null
            ? String(driver.driver)
            : driver.same_name.length > 0
              ? UNDECIDED
              : '',
        ]),
      );
      importRound = '';
    } catch (problem) {
      lists.error =
        problem instanceof SyntaxError ? t('api_error.invalid_result_file') : failed(problem);
    }
  }

  const importUndecided = $derived(Object.values(importDrivers).includes(UNDECIDED));

  function cancelImport() {
    importFile = null;
    preview = null;
  }

  async function runImport() {
    if (!shown || preview === null || importUndecided) return;
    const id = shown.id;
    const file = importFile;
    const drivers = preview.drivers.map((driver) => ({
      key: driver.key,
      driver: importDrivers[driver.key] === '' ? null : Number(importDrivers[driver.key]),
    }));
    const round = importRound === '' ? null : Number(importRound);
    if (await lists.change(() => api.importIntoSeries(id, file, drivers, round))) cancelImport();
  }

  // ---- certificates ----

  let certificateTexts = $state<CertificateTexts>({
    event: '',
    location: '',
    date: '',
    signature: '',
  });
  $effect(() => {
    if (detail !== null) certificateTexts = seriesTexts(detail, language, t);
  });
  const certificates = $derived(detail === null ? [] : seriesCertificatesOf(detail, language));
</script>

<Notice notice={lists.message} overEditor={formOpen} />

{#snippet seriesTable(rows: Series[], title: string, empty: string)}
  <DataTable
    {rows}
    {columns}
    key={(row) => row.id}
    {t}
    label={title}
    {empty}
    loading={!lists.loaded && lists.error === null}
    toolbar={rows === groups.open && mayEdit ? tools : undefined}
    rowOpen={(series) => onopen({ kind: 'view', id: String(series.id) })}
    search={false}
  >
    {#snippet cell(series, column)}
      {#if column.id === 'name'}
        <a
          class="title"
          href={pageUrl('series', { kind: 'view', id: String(series.id) })}
          onclick={(event) => {
            event.preventDefault();
            onopen({ kind: 'view', id: String(series.id) });
          }}
        >
          {series.name}
        </a>
      {:else if column.text}
        {column.text(series)}
      {:else}
        <div class="row-actions">
          <IconButton
            icon={Eye}
            label={t('series.open')}
            onclick={() => onopen({ kind: 'view', id: String(series.id) })}
          />
          {#if mayEdit && !series.closed}
            <IconButton
              icon={Pencil}
              label={t('series.edit')}
              onclick={() => onopen({ kind: 'edit', id: String(series.id) })}
            />
          {/if}
          {#if mayEdit}
            <DeleteButton label={t('series.delete')} onclick={() => remove(series)} />
          {/if}
        </div>
      {/if}
    {/snippet}
  </DataTable>
{/snippet}

{#snippet tools()}
  <button class="primary" onclick={() => onopen({ kind: 'new' })}>
    <Plus />{t('series.new')}
  </button>
{/snippet}

{#if editor === null || (!formOpen && editor.kind !== 'view' && editor.kind !== 'certificates')}
  <section class="list-page">
    <h2>{t('series.title')}</h2>
    {@render seriesTable(groups.open, t('series.title'), t('series.none'))}
    {#if groups.closed.length > 0}
      <h3>{t('series.closed_list')}</h3>
      {@render seriesTable(groups.closed, t('series.closed_list'), '')}
    {/if}
  </section>
{:else if formOpen}
  <EditorPanel
    {t}
    title={editor?.kind === 'new' ? t('series.new') : t('series.edit')}
    {form}
    onsave={save}
    onsaved={() => onopen({ kind: 'view', id: String(savedId) })}
    onback={onclose}
  >
    <label>
      <span>{t('series.name')}</span>
      <input
        bind:value={input.name}
        required
        maxlength={limits.series_name_chars}
        autocomplete="off"
      />
    </label>
    <div class="labelled">
      <span class="with-help">
        <label for="series-kind">{t('series.kind')}</label>
        <HelpTip {t} topic={t('series.kind')} text={t('series.kind_hint')} />
      </span>
      <select id="series-kind" bind:value={input.kind}>
        <option value="drivers">{t('series.kind.drivers')}</option>
        <option value="teams">{t('series.kind.teams')}</option>
      </select>
    </div>

    <fieldset>
      <legend>{t('series.scheme')}</legend>
      <label>
        <span>{t('series.template')}</span>
        <select value="" onchange={(event) => chooseTemplate(event.currentTarget.value)}>
          <option value="">{t('series.template_pick')}</option>
          {#each schemes.builtin as each (each.name)}
            <option value="builtin:{each.name}">{t(`series.builtin.${each.name as 'f1'}`)}</option>
          {/each}
          {#each schemes.saved as each (each.id)}
            <option value="saved:{each.id}">{each.name}</option>
          {/each}
        </select>
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={input.scheme.linear} />
        {t('series.linear')}
      </label>
      <div class="labelled">
        <span class="with-help">
          <label for="series-points">{t('series.points')}</label>
          <HelpTip
            {t}
            topic={t('series.points')}
            text={input.scheme.linear ? t('series.linear_hint') : t('series.points_hint')}
          />
        </span>
        <input
          id="series-points"
          bind:value={pointsTyped}
          disabled={input.scheme.linear}
          placeholder="25, 18, 15, 12, 10, 8, 6, 4, 2, 1"
          aria-invalid={typedPoints === null}
          autocomplete="off"
        />
      </div>
      <div class="pair">
        <label>
          <span>{t('series.fastest_lap')}</span>
          <input
            type="number"
            min="0"
            max={limits.series_points}
            bind:value={input.scheme.fastest_lap}
          />
        </label>
        <label>
          <span>{t('series.pole')}</span>
          <input type="number" min="0" max={limits.series_points} bind:value={input.scheme.pole} />
        </label>
      </div>
      <label>
        <span>{t('series.participation')}</span>
        <input
          type="number"
          min="0"
          max={limits.series_points}
          bind:value={input.scheme.participation}
        />
      </label>
      <div class="inline-fields">
        <input
          class="template-name"
          bind:value={templateName}
          placeholder={t('series.template_name')}
          aria-label={t('series.template_name')}
          maxlength={limits.series_name_chars}
        />
        <button type="button" onclick={saveTemplate} disabled={templateName.trim() === ''}>
          <Plus />{t('series.save_template')}
        </button>
      </div>
      {#if schemes.saved.length > 0}
        <ul class="templates">
          {#each schemes.saved as each (each.id)}
            <li>
              <span>{each.name}</span>
              <DeleteButton
                label={t('series.delete_template')}
                onclick={() => removeTemplate(each.id, each.name)}
              />
            </li>
          {/each}
        </ul>
      {/if}
    </fieldset>

    <div class="pair">
      <div class="labelled">
        <span class="with-help">
          <label for="series-drop">{t('series.drop_results')}</label>
          <HelpTip {t} topic={t('series.drop_results')} text={t('series.drop_hint')} />
        </span>
        <input
          id="series-drop"
          type="number"
          min="0"
          max={limits.series_drop_results}
          bind:value={input.drop_results}
        />
      </div>
      <label>
        <span>{t('series.tie_break')}</span>
        <select bind:value={input.tie_break}>
          <option value="places">{t('series.tie_break.places')}</option>
          <option value="last_round">{t('series.tie_break.last_round')}</option>
          <option value="shared">{t('series.tie_break.shared')}</option>
        </select>
      </label>
    </div>
  </EditorPanel>
{:else if editor?.kind === 'certificates' && detail !== null}
  <CertificatePrint
    {api}
    {t}
    {language}
    {role}
    title={detail.series.name}
    {certificates}
    podium={() => seriesPodiumIndices(detail!)}
    key={detail.series.id}
    bind:texts={certificateTexts}
    subtitle={t('series.standings')}
    trackLogo={printTrackLogo(printSettings)}
    onkeep={() => {}}
    onreset={() => detail && (certificateTexts = seriesTexts(detail, language, t))}
    resetDisabled={false}
    hint={t('certificates.not_saved')}
    onback={() => onopen({ kind: 'view', id: String(detail!.series.id) })}
    onfailed={(problem) => (lists.error = failed(problem))}
  />
{:else if detail !== null && shown !== null}
  <section class="series">
    <div class="actions no-print">
      <button onclick={onclose}><ArrowLeft />{t('table.back')}</button>
      <button onclick={() => window.print()}><Printer />{t('results.print')}</button>
      <a
        class="button"
        href={pageUrl('series', { kind: 'certificates', id: String(shown.id) })}
        onclick={(event) => {
          event.preventDefault();
          onopen({ kind: 'certificates', id: String(shown!.id) });
        }}
      >
        <Award />{t('results.certificates')}
      </a>
      <a class="button" href={seriesExportUrl(shown.id, 'json')} download>
        <FileBraces />{t('results.export_json')}
      </a>
      <a class="button" href={seriesExportUrl(shown.id, 'csv')} download>
        <FileSpreadsheet />{t('results.export_csv')}
      </a>
      {#if mayEdit}
        {#if !shown.closed}
          <button onclick={() => onopen({ kind: 'edit', id: String(shown!.id) })}>
            <Pencil />{t('series.edit')}
          </button>
          <button onclick={() => setClosed(true)}><Lock />{t('series.close')}</button>
        {:else}
          <button onclick={() => setClosed(false)}><LockOpen />{t('series.reopen')}</button>
        {/if}
        <button class="danger" onclick={() => remove(shown!)}>
          <Trash />{t('series.delete')}
        </button>
      {/if}
    </div>

    <article class="sheet">
      <PrintHeader
        {t}
        logos={printoutLogos(
          printSettings,
          printTrackLogo(printSettings),
          appearance.logo('display', 'light'),
        )}
      />
      <h2>
        {shown.name}
        {#if shown.closed}<span class="state-badge">{t('series.closed')}</span>{/if}
      </h2>
      <dl class="facts">
        <dt>{t('series.kind')}</dt>
        <dd>{t(`series.kind.${shown.kind}`)}</dd>
        <dt>{t('series.points')}</dt>
        <dd>
          {shown.scheme.linear ? t('series.linear') : pointsText(shown.scheme.points ?? []) || '–'}
          {#if shown.scheme.fastest_lap}
            · {t('series.bonus_fastest_lap', { points: shown.scheme.fastest_lap })}
          {/if}
          {#if shown.scheme.pole}· {t('series.bonus_pole', { points: shown.scheme.pole })}{/if}
          {#if shown.scheme.participation}
            · {t('series.bonus_participation', { points: shown.scheme.participation })}
          {/if}
        </dd>
        <dt>{t('series.drop_results')}</dt>
        <dd>{shown.drop_results}</dd>
        <dt>{t('series.tie_break')}</dt>
        <dd>{t(`series.tie_break.${shown.tie_break}`)}</dd>
      </dl>

      <h3>{t('series.standings')}</h3>
      {#if detail.table.rows.length === 0}
        <p class="muted">{t('series.no_results')}</p>
      {:else}
        <div class="table-frame">
          <table class="standings">
            <thead>
              <tr>
                <th class="num">{t('results.column.position')}</th>
                <th>{t(shown.kind === 'teams' ? 'series.team' : 'results.column.driver')}</th>
                <th class="num">{t('series.total')}</th>
                {#each shown.rounds as round, index (round.id)}
                  <th class="num">
                    {#if round.race !== null}
                      <a class="title" href={resultHref(round.race)}>
                        {roundLabel(round, index, t)}
                      </a>
                    {:else}
                      {roundLabel(round, index, t)}
                    {/if}
                  </th>
                {/each}
              </tr>
            </thead>
            <tbody>
              {#each detail.table.rows as row (row.competitor.id)}
                <tr>
                  <td class="num">{row.place}.</td>
                  <td>{shownName(row.competitor)}</td>
                  <td class="num total">{row.total}</td>
                  {#each row.cells as cell, index (index)}
                    <td
                      class="num"
                      class:dropped={cell.dropped}
                      title={cell.bonus > 0
                        ? t('series.with_bonus', { points: cell.bonus })
                        : undefined}
                    >
                      {#if cell.dropped}<s>{cellText(cell)}</s>{:else}{cellText(cell)}{/if}
                    </td>
                  {/each}
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        <p class="hint">{t('series.legend')}</p>
      {/if}

      <h3>{t('series.calendar')}</h3>
      {#if shown.rounds.length === 0}
        <p class="muted">{t('series.no_rounds')}</p>
      {/if}
      {#each roundsByMonth(shown.rounds) as month (month.month)}
        <h4>
          {month.month === '' ? t('series.no_date') : formatMonth(month.month, language)}
        </h4>
        <ul class="calendar">
          {#each month.rounds as { round, index } (round.id)}
            {@const race = resultOf(round.race)}
            {@const qualifying = resultOf(round.qualifying)}
            <li>
              {#if editingRound === round.id}
                <form class="round-form" onsubmit={saveRound}>
                  <input
                    bind:value={roundInput.name}
                    placeholder={t('series.round_number', { number: index + 1 })}
                    aria-label={t('series.round_name')}
                    maxlength={limits.series_name_chars}
                  />
                  <input
                    type="date"
                    value={roundInput.date ?? ''}
                    oninput={(event) => (roundInput.date = event.currentTarget.value || null)}
                    aria-label={t('series.round_date')}
                  />
                  <select bind:value={roundInput.track} aria-label={t('series.round_track')}>
                    <option value={null}>{t('series.any_track')}</option>
                    {#each tracks as track (track.id)}
                      <option value={track.id}>{track.profile.name}</option>
                    {/each}
                  </select>
                  <button class="primary" type="submit"><Check />{t('action.save')}</button>
                  <button type="button" onclick={() => (editingRound = null)}>
                    <X />{t('action.cancel')}
                  </button>
                </form>
              {:else}
                <span class="when">
                  {round.date === null ? '–' : formatDate(round.date, language, 'weekday')}
                </span>
                <strong>{roundLabel(round, index, t)}</strong>
                {#if round.track}<span class="muted">{trackName(round.track)}</span>{/if}
                <span class="slots">
                  {#if race}
                    <a class="title" href={resultHref(race.id)}>
                      {withName(race.name, t('series.race_result'), t)} ·
                      {formatWhen(race.started_at, language)}
                    </a>
                    {#if race.imported}<span class="muted">({t('series.imported')})</span>{/if}
                    {#if editable}
                      <IconButton
                        icon={X}
                        label={t('series.unassign')}
                        onclick={() => unassign(race.id)}
                      />
                    {/if}
                  {:else}
                    <span class="muted">{t('series.open_round')}</span>
                  {/if}
                  {#if qualifying}
                    <a class="title" href={resultHref(qualifying.id)}>
                      {withName(qualifying.name, t('series.qualifying_result'), t)}
                    </a>
                    {#if editable}
                      <IconButton
                        icon={X}
                        label={t('series.unassign')}
                        onclick={() => unassign(qualifying.id)}
                      />
                    {/if}
                  {/if}
                </span>
                {#if editable}
                  <span class="row-actions no-print">
                    <IconButton
                      icon={Pencil}
                      label={t('series.edit_round')}
                      onclick={() => editRound(round)}
                    />
                    <DeleteButton
                      label={t('series.delete_round')}
                      onclick={() => removeRound(round, index)}
                    />
                  </span>
                {/if}
              {/if}
            </li>
          {/each}
        </ul>
      {/each}
    </article>

    {#if editable}
      <form class="panel form no-print" onsubmit={addRound}>
        <h3>{t('series.add_round')}<HelpTip {t} text={t('series.assign_hint')} /></h3>
        <div class="pair">
          <label>
            <span>{t('series.round_name')}</span>
            <input
              bind:value={newRound.name}
              placeholder={t('series.round_number', { number: shown.rounds.length + 1 })}
              maxlength={limits.series_name_chars}
            />
          </label>
          <label>
            <span>{t('series.round_date')}</span>
            <input
              type="date"
              value={newRound.date ?? ''}
              oninput={(event) => (newRound.date = event.currentTarget.value || null)}
            />
          </label>
        </div>
        <label>
          <span>{t('series.round_track')}</span>
          <select bind:value={newRound.track}>
            <option value={null}>{t('series.any_track')}</option>
            {#each tracks as track (track.id)}
              <option value={track.id}>{track.profile.name}</option>
            {/each}
          </select>
        </label>
        <div class="buttons">
          <button class="primary" type="submit"><Plus />{t('series.add_round')}</button>
        </div>
      </form>

      <section class="panel form no-print">
        <h3>{t('series.import')}<HelpTip {t} text={t('series.import_hint')} /></h3>
        {#if preview === null}
          <div>
            <FilePicker
              label={t('series.import_choose')}
              icon={Upload}
              accept=".json,application/json"
              onpick={(files) => void pickImport(files[0])}
            />
          </div>
        {:else}
          <p>
            {withName(
              preview.name,
              preview.slot === 'race' ? t('series.race_result') : t('series.qualifying_result'),
              t,
            )} ·
            {preview.track.name} ·
            {formatWhen(preview.started_at, language)}
          </p>
          <div class="table-frame">
            <table>
              <thead>
                <tr>
                  <th>{t('series.import_in_file')}</th>
                  <th>{t('series.import_here')}</th>
                </tr>
              </thead>
              <tbody>
                {#each preview.drivers as driver (driver.key)}
                  <tr>
                    <td>{shownName(driver)}</td>
                    <td>
                      <select
                        bind:value={importDrivers[driver.key]}
                        aria-label={t('series.import_here')}
                      >
                        {#if driver.driver === null && driver.same_name.length > 0}
                          <option value={UNDECIDED} disabled>{t('clash.choose')}</option>
                        {/if}
                        <option value="">{t('series.import_new_driver')}</option>
                        {#each localGroups as [heading, drivers] (heading)}
                          <optgroup label={heading}>
                            {#each drivers as local (local.id)}
                              <option value={String(local.id)}>{local.name}</option>
                            {/each}
                          </optgroup>
                        {/each}
                      </select>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
          <label>
            <span>{t('series.import_round')}</span>
            <select bind:value={importRound}>
              <option value="">{t('series.next_open_round')}</option>
              {#each shown.rounds as round, index (round.id)}
                <option value={String(round.id)}>{roundLabel(round, index, t)}</option>
              {/each}
            </select>
          </label>
          {#if importUndecided}
            <p class="warning" role="status">{t('series.import_undecided')}</p>
          {/if}
          <div class="buttons">
            <button class="primary" disabled={importUndecided} onclick={runImport}>
              <Upload />{t('series.import_run')}
            </button>
            <button onclick={cancelImport}><X />{t('action.cancel')}</button>
          </div>
        {/if}
      </section>
    {/if}
  </section>
{/if}

<style>
  .series {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .danger {
    margin-left: auto;
  }

  .sheet > dl {
    margin-block: 1em;
  }

  .standings .total {
    font-weight: 700;
  }

  .standings .dropped {
    color: var(--muted);
  }

  .calendar {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .calendar li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1rem;
  }

  .calendar .when {
    min-width: 7em;
    font-variant-numeric: tabular-nums;
  }

  .calendar .slots {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem 0.75rem;
  }

  .round-form {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: center;
  }

  .template-name {
    flex: 1 1 14em;
    min-width: 0;
  }

  .templates {
    margin: 0;
    padding-left: 1.5em;
  }

  .templates li {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  @media print {
    .no-print {
      display: none;
    }

    .sheet table {
      break-inside: avoid;
    }
  }
</style>
