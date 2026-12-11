<script lang="ts">
  import { confirmDialog } from './lib/confirm';
  import { entryName, lapsPerDriver, teamDrivers } from './lib/teams';
  import {
    ApiError,
    resultExportUrl,
    resultTimingUrl,
    type Api,
    type ResultSummary,
    type ResultEntry,
    type Role,
    type SavedResult,
    failureText,
  } from './lib/api';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { can } from './lib/permissions';
  import { pageUrl, type Editor } from './lib/menu';
  import type { Column } from './lib/table';
  import DataTable from './DataTable.svelte';
  import IconButton from './IconButton.svelte';
  import { hasTiming, speedOf, timingSummary } from './lib/timing';
  import { formatSpeed } from './lib/views/speed';
  import {
    formatSeconds,
    formatWhen,
    groupRuns,
    markedLapTimes,
    resultLength,
    resultTitle,
    raceProfileName,
  } from './lib/results';
  import { formatLogClock, logUrl, printedEvents } from './lib/eventLog';
  import { analysisUrl, eventLabel } from './lib/analysis';
  import {
    resultPenaltyFromInput,
    resultPenaltyKinds,
    resultPenaltyText,
    type PenaltyKind,
  } from './lib/penalties';
  import {
    CORRECTION_KINDS,
    correctionFromInput,
    resultCorrectable,
    resultCorrection,
    resultCorrectionText,
    revocableResultCorrections,
    type CorrectionKind,
  } from './lib/corrections';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ChartLine from '@lucide/svelte/icons/chart-line';
  import FileBraces from '@lucide/svelte/icons/file-braces';
  import FileSpreadsheet from '@lucide/svelte/icons/file-spreadsheet';
  import Gavel from '@lucide/svelte/icons/gavel';
  import PencilLine from '@lucide/svelte/icons/pencil-line';
  import Printer from '@lucide/svelte/icons/printer';
  import ScrollText from '@lucide/svelte/icons/scroll-text';
  import Trash from '@lucide/svelte/icons/trash';
  import Undo2 from '@lucide/svelte/icons/undo-2';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** The logged-in user's role; `null`: watching without login. */
    role: Role | null;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
    /** The result shown instead of the list (`view`), if any. */
    editor: Editor | null;
    onopen: (editor: Editor) => void;
    onclose: () => void;
  }

  let { api, t, language, role, onloginchange, editor, onopen, onclose }: Props = $props();

  let list = $state<ResultSummary[]>([]);
  let open = $state<SavedResult | null>(null);
  let error = $state<string | null>(null);
  let loaded = $state(false);

  /** The columns of the list; unsorted, the results of a run stay
   * together, newest first. */
  const columns = $derived<Column<ResultSummary>[]>([
    {
      id: 'when',
      label: t('results.when'),
      sort: (row) => row.ended_at,
      text: (row) => formatWhen(row.ended_at, language),
    },
    { id: 'title', label: t('results.column.run'), text: (row) => resultTitle(row, t) },
    {
      id: 'track',
      label: t('results.track'),
      sort: (row) => row.track.name,
      text: (row) => row.track.name,
    },
    {
      id: 'race_profile',
      label: t('results.race_profile'),
      sort: (row) => raceProfileName(row, t),
      text: (row) => raceProfileName(row, t),
    },
    {
      id: 'winner',
      label: t('results.column.winner'),
      sort: (row) => row.winner?.name ?? null,
      text: (row) => row.winner?.name ?? '',
    },
    {
      id: 'entries',
      label: t('results.column.entries'),
      sort: (row) => row.entries,
      numeric: true,
    },
    { id: 'actions', label: '' },
  ]);
  const rows = $derived(groupRuns(list).flat());
  /** The event log as printed: without the passes. */
  const printed = $derived(printedEvents(open?.result.events ?? []));

  /** The lengths of an entry's pit stops, for a tooltip. */
  const pitTitle = (entry: ResultEntry) =>
    (entry.pit_stops ?? []).map((stop) => `${formatSeconds(stop.stood_s)} s`).join(', ');
  const entryNameOf = (entry: ResultEntry | undefined) => (entry ? entryName(entry) : null);
  const nameOf = (lane: number) =>
    entryNameOf(open?.result.entries.find((entry) => entry.lane === lane + 1)) ??
    t('lane.name', { number: lane + 1 });
  const mayDelete = $derived(can(role, 'delete_results'));
  const mayPenalize = $derived(can(role, 'give_penalties'));
  const mayCorrect = $derived(can(role, 'correct_laps'));

  /** The penalty form: the entry (by index), its kind and amount. */
  let target = $state(0);
  let kind = $state<PenaltyKind>('time');
  let amount = $state(5);
  let replacement = $state(20);
  let reason = $state('');
  const kinds = $derived(open ? resultPenaltyKinds(open.result.kind) : []);
  const penalty = $derived(resultPenaltyFromInput(kind, amount, replacement));
  $effect(() => {
    if (kinds.length > 0 && !kinds.includes(kind)) kind = kinds[0];
  });

  async function givePenalty(event: SubmitEvent) {
    event.preventDefault();
    const entry = open?.result.entries[target];
    if (!open || !entry || penalty === null) return;
    if (
      penalty.kind === 'disqualified' &&
      !(await confirmDialog(
        t,
        t('penalties.confirm_disqualify', { name: entryName(entry) ?? '' }),
        {
          danger: true,
        },
      ))
    )
      return;
    error = null;
    const name = reason.trim();
    try {
      open = await api.givePenalty(open.id, {
        lane: entry.lane,
        driver: entry.driver?.id ?? null,
        penalty,
        ...(name === '' ? {} : { name }),
      });
      reason = '';
    } catch (problem) {
      failed(problem);
    }
  }

  async function revokePenalty(id: number) {
    if (!open || !(await confirmDialog(t, t('penalties.confirm_revoke')))) return;
    error = null;
    try {
      open = await api.revokePenalty(open.id, id);
    } catch (problem) {
      failed(problem);
    }
  }

  /** The correction form: the entry (by index), its kind, lap and value. */
  let correctTarget = $state(0);
  let correctKind = $state<CorrectionKind>('split_lap');
  let correctLap = $state(1);
  let correctValue = $state(1);
  const correction = $derived(correctionFromInput(correctKind, correctLap, correctValue));
  const correctable = $derived(open !== null && resultCorrectable(open.result.kind));
  const revocableCorrections = $derived(revocableResultCorrections(open?.result.corrections ?? []));

  async function correct(event: SubmitEvent) {
    event.preventDefault();
    const entry = open?.result.entries[correctTarget];
    if (!open || !entry || correction === null) return;
    error = null;
    try {
      open = await api.correct(open.id, {
        lane: entry.lane,
        driver: entry.driver?.id ?? null,
        correction: resultCorrection(correction),
      });
    } catch (problem) {
      failed(problem);
    }
  }

  async function revokeCorrection(id: number) {
    if (!open || !(await confirmDialog(t, t('corrections.confirm_revoke')))) return;
    error = null;
    try {
      open = await api.revokeCorrection(open.id, id);
    } catch (problem) {
      failed(problem);
    }
  }

  function failed(problem: unknown) {
    error = failureText(problem, t, onloginchange);
  }

  async function load() {
    error = null;
    try {
      list = await api.results();
    } catch (problem) {
      failed(problem);
    }
    loaded = true;
  }

  /** Shows the result the path names; back to the list for one that
   * does not exist. */
  async function show(id: string) {
    error = null;
    open = null;
    const number = Number(id);
    try {
      if (!Number.isInteger(number)) throw new ApiError('unknown_result');
      open = await api.result(number);
    } catch (problem) {
      failed(problem);
      onclose();
    }
  }

  $effect(() => {
    if (editor?.kind === 'view') void show(editor.id);
    else open = null;
  });

  async function remove(id: number) {
    if (
      !(await confirmDialog(t, t('results.confirm_delete'), {
        confirm: t('action.delete'),
        danger: true,
      }))
    )
      return;
    error = null;
    try {
      await api.deleteResult(id);
      onclose();
    } catch (problem) {
      failed(problem);
    }
    await load();
  }

  $effect(() => {
    void load();
  });

  // Paper is white: print in the light theme whatever the screen shows.
  let screenTheme: string | undefined;
  function beforePrint() {
    screenTheme = document.documentElement.dataset.theme;
    document.documentElement.dataset.theme = 'light';
  }
  function afterPrint() {
    if (screenTheme !== undefined) document.documentElement.dataset.theme = screenTheme;
  }
</script>

<svelte:window onbeforeprint={beforePrint} onafterprint={afterPrint} />

<section class="results">
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if open}
    {@const result = open.result}
    {@const overall = result.kind === 'meeting'}
    {@const withPits = !overall && result.entries.some((e) => (e.pit_stops ?? []).length > 0)}
    <div class="actions no-print">
      <button onclick={onclose}><ArrowLeft />{t('results.back')}</button>
      <button onclick={() => window.print()}><Printer />{t('results.print')}</button>
      <a class="button" href={resultExportUrl(open.id, 'json')} download>
        <FileBraces />{t('results.export_json')}
      </a>
      <a class="button" href={resultExportUrl(open.id, 'csv')} download>
        <FileSpreadsheet />{t('results.export_csv')}
      </a>
      {#if hasTiming(result.entries)}
        <a class="button" href={resultTimingUrl(open.id)} download>
          <FileSpreadsheet />{t('results.export_timing_csv')}
        </a>
      {/if}
      {#if !overall}
        <a class="button" href={analysisUrl(open.id)}><ChartLine />{t('results.analysis')}</a>
        <a class="button" href={logUrl(open.id)}><ScrollText />{t('results.log')}</a>
      {/if}
      {#if mayDelete}
        <button class="danger" onclick={() => remove(open!.id)}>
          <Trash />{t('results.delete')}
        </button>
      {/if}
    </div>

    <article class="sheet">
      <h2>{resultTitle(result, t)}</h2>
      <dl>
        <dt>{t('results.when')}</dt>
        <dd>{formatWhen(result.started_at, language)} – {formatWhen(result.ended_at, language)}</dd>
        <dt>{t('results.track')}</dt>
        <dd>{result.track.name}</dd>
        <dt>{t('results.race_profile')}</dt>
        <dd>
          {raceProfileName(result, t)}
          {#if result.length}· {resultLength(result.length, t)}{/if}
        </dd>
      </dl>

      <div class="table-frame">
        <table>
          <thead>
            <tr>
              <th class="num">{t('results.column.position')}</th>
              {#if !overall}<th class="num">{t('results.column.lane')}</th>{/if}
              <th>{t('results.column.driver')}</th>
              <th>{t('results.column.car')}</th>
              {#if overall}<th class="num">{t('results.column.heats')}</th>{/if}
              <th class="num">{t('results.column.laps')}</th>
              <th class="num">{t('results.column.time')}</th>
              <th class="num">{t('results.column.best')}</th>
              <th class="num">{t('results.column.penalty')}</th>
              {#if withPits}<th class="num">{t('results.column.pit_stops')}</th>{/if}
            </tr>
          </thead>
          <tbody>
            {#each result.entries as entry (entry.position)}
              <tr>
                <td class="num">{entry.position}</td>
                {#if !overall}<td class="num">{entry.lane ?? ''}</td>{/if}
                <td>
                  {entryName(entry) ?? ''}
                  {#if entry.disqualified}
                    <span class="muted">({t('penalty.badge.disqualified')})</span>
                  {:else if !entry.finished && (result.kind === 'race' || result.kind === 'heat')}
                    <span class="muted">({t('results.not_finished')})</span>
                  {/if}
                  {#if entry.team}
                    <div class="muted">
                      {lapsPerDriver(entry)
                        .map((row) =>
                          t('results.team_laps', { name: row.driver.name, laps: row.laps }),
                        )
                        .join(' · ')}
                    </div>
                  {/if}
                </td>
                <td>{entry.car?.name ?? ''}</td>
                {#if overall}<td class="num">{entry.heats ?? ''}</td>{/if}
                <td class="num">
                  {entry.laps}
                  {#if entry.laps_deducted}
                    <span class="muted">
                      ({t('penalty.badge.laps', { count: entry.laps_deducted })})
                    </span>
                  {/if}
                </td>
                <td class="num">{entry.time_s === null ? '–' : formatSeconds(entry.time_s)}</td>
                <td class="num">{formatSeconds(entry.best_lap_s)}</td>
                <td class="num">{entry.penalty_s > 0 ? formatSeconds(entry.penalty_s) : ''}</td>
                {#if withPits}
                  <td class="num" title={pitTitle(entry)}>{(entry.pit_stops ?? []).length}</td>
                {/if}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>

      {#if (result.standings_after ?? []).length > 0}
        <h3>{t('results.standings_after')}</h3>
        <div class="table-frame">
          <table>
            <thead>
              <tr>
                <th class="num">{t('results.column.position')}</th>
                <th>{t('results.column.driver')}</th>
                <th class="num">{t('results.column.heats')}</th>
                <th class="num">{t('results.column.laps')}</th>
                <th class="num">{t('results.column.time')}</th>
              </tr>
            </thead>
            <tbody>
              {#each result.standings_after ?? [] as standing (standing.position)}
                <tr>
                  <td class="num">{standing.position}</td>
                  <td>{entryName(standing) ?? ''}</td>
                  <td class="num">{standing.heats ?? ''}</td>
                  <td class="num">{standing.laps}</td>
                  <td class="num">
                    {standing.time_s === null ? '–' : formatSeconds(standing.time_s)}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}

      {#if (result.penalties ?? []).length > 0 || (mayPenalize && kinds.length > 0)}
        <h3>{t('penalties.title')}</h3>
        {#if (result.penalties ?? []).length > 0}
          <div class="table-frame">
            <table class="penalty-table">
              <tbody>
                {#each result.penalties ?? [] as given (given.id)}
                  <tr class:revoked={given.status === 'revoked'}>
                    <td>
                      {given.driver?.name ?? (given.lane === null ? '' : nameOf(given.lane - 1))}
                    </td>
                    <td class="what">
                      {resultPenaltyText(given.penalty, t)}
                      {#if given.name}· {given.name}{/if}
                    </td>
                    <td class="muted">
                      {given.at_s === null
                        ? t('results.penalty_after')
                        : t('penalties.lap', { lap: given.lap })}
                      {#if given.source !== 'race_control'}· {t(
                          `penalties.source.${given.source}`,
                        )}{/if}
                      {#if given.status !== 'active'}· {t(`penalties.status.${given.status}`)}{/if}
                    </td>
                    {#if mayPenalize}
                      <td class="no-print">
                        {#if given.status !== 'revoked'}
                          <button onclick={() => revokePenalty(given.id)}>
                            <Undo2 />{t('penalties.revoke')}
                          </button>
                        {/if}
                      </td>
                    {/if}
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
        {#if mayPenalize && kinds.length > 0}
          <form class="give-penalty no-print" onsubmit={givePenalty}>
            <select bind:value={target} aria-label={t('penalties.driver')}>
              {#each result.entries as entry, index (entry.position)}
                <option value={index}>
                  {entryName(entry) ?? `${t('results.column.lane')} ${entry.lane ?? ''}`}
                </option>
              {/each}
            </select>
            <select bind:value={kind} aria-label={t('penalties.kind')}>
              {#each kinds as k (k)}
                <option value={k}>{t(`penalties.kind.${k}`)}</option>
              {/each}
            </select>
            {#if kind === 'time' || kind === 'laps'}
              <label class="amount">
                <input
                  type="number"
                  min={kind === 'time' ? 0.1 : 1}
                  step={kind === 'time' ? 0.1 : 1}
                  bind:value={amount}
                />
                {kind === 'time' ? t('penalties.unit_seconds') : t('penalties.unit_laps')}
              </label>
            {:else if kind === 'stop_and_go'}
              <label class="amount">
                {t('results.penalty_replacement')}
                <input type="number" min="0" step="0.1" bind:value={replacement} />
                {t('penalties.unit_seconds')}
              </label>
            {/if}
            <input
              type="text"
              maxlength="60"
              placeholder={t('penalties.reason')}
              bind:value={reason}
            />
            <button class="primary" disabled={penalty === null}>
              <Gavel />{t('penalties.give')}
            </button>
          </form>
        {/if}
      {/if}

      {#if (result.corrections ?? []).length > 0 || (mayCorrect && correctable)}
        <h3>{t('corrections.title')}</h3>
        {#if (result.corrections ?? []).length > 0}
          <div class="table-frame">
            <table class="penalty-table">
              <tbody>
                {#each result.corrections ?? [] as made (made.id)}
                  <tr class:revoked={made.revoked}>
                    <td>
                      {made.driver?.name ?? (made.lane === null ? '' : nameOf(made.lane - 1))}
                    </td>
                    <td class="what">{resultCorrectionText(made.correction, t)}</td>
                    <td class="muted">
                      {made.at_s === null ? t('results.penalty_after') : formatLogClock(made.at_s)}
                      {#if made.revoked}· {t('corrections.revoked')}{/if}
                    </td>
                    {#if mayCorrect}
                      <td class="no-print">
                        {#if revocableCorrections.has(made.id)}
                          <button onclick={() => revokeCorrection(made.id)}>
                            <Undo2 />{t('corrections.revoke')}
                          </button>
                        {/if}
                      </td>
                    {/if}
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
        {#if mayCorrect && correctable}
          <form class="give-penalty no-print" onsubmit={correct}>
            <select bind:value={correctTarget} aria-label={t('corrections.driver')}>
              {#each result.entries as entry, index (entry.position)}
                <option value={index}>
                  {entryName(entry) ?? `${t('results.column.lane')} ${entry.lane ?? ''}`}
                </option>
              {/each}
            </select>
            <select bind:value={correctKind} aria-label={t('corrections.kind')}>
              {#each CORRECTION_KINDS as k (k)}
                <option value={k}>{t(`corrections.kind.${k}`)}</option>
              {/each}
            </select>
            {#if correctKind !== 'adjust_laps'}
              <label class="amount">
                {t('corrections.lap')}
                <input type="number" min="1" step="1" bind:value={correctLap} />
              </label>
            {/if}
            {#if correctKind === 'set_lap_time'}
              <label class="amount">
                {t('corrections.seconds')}
                <input type="number" min="0.001" step="0.001" bind:value={correctValue} />
              </label>
            {:else if correctKind === 'adjust_laps'}
              <label class="amount">
                {t('corrections.laps')}
                <input type="number" step="1" bind:value={correctValue} />
              </label>
            {/if}
            <button class="primary" disabled={correction === null}>
              <PencilLine />{t('corrections.correct')}
            </button>
          </form>
        {/if}
      {/if}

      {#if !overall && result.entries.some((entry) => entry.lap_times_s.length > 0)}
        <h3>{t('results.lap_times')}</h3>
        <div class="laps">
          {#each result.entries as entry (entry.position)}
            {#if entry.lap_times_s.length > 0}
              <div class="table-frame compact fit">
                <table>
                  <caption>
                    {entry.position}. {entryName(entry) ??
                      `${t('results.column.lane')} ${entry.lane}`}
                  </caption>
                  <tbody>
                    {#each markedLapTimes(entry.lap_times_s) as lap (lap.lap)}
                      <tr class:best={lap.best}>
                        <td class="num muted">{lap.lap}</td>
                        <td class="num">{formatSeconds(lap.time)}</td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
            {/if}
          {/each}
        </div>
      {/if}

      {#if !overall && hasTiming(result.entries)}
        <h3>{t('results.timing')}</h3>
        <div class="laps">
          {#each result.entries as entry (entry.position)}
            {@const timing = timingSummary(entry)}
            {#if timing}
              <div class="table-frame compact fit">
                <table>
                  <caption>
                    {entry.position}. {entryName(entry) ??
                      `${t('results.column.lane')} ${entry.lane}`}
                    {#if timing.idealLap !== null}
                      · {t('results.ideal_lap', { time: formatSeconds(timing.idealLap) })}
                    {/if}
                  </caption>
                  <thead>
                    <tr>
                      <th class="num muted">{t('analysis.lap')}</th>
                      {#each timing.bestSectors as _, sector (sector)}
                        <th class="num">{t('analysis.sector', { sector: sector + 1 })}</th>
                      {/each}
                      {#if timing.topSpeed}<th class="num">km/h</th>{/if}
                    </tr>
                  </thead>
                  <tbody>
                    {#each entry.lap_timing ?? [] as lap (lap.lap)}
                      <tr>
                        <td class="num muted">{lap.lap}</td>
                        {#each timing.bestSectors as best, sector (sector)}
                          {@const time = lap.sectors_s?.[sector] ?? null}
                          <td class="num" class:best={time !== null && time === best}>
                            {time === null ? '–' : formatSeconds(time)}
                          </td>
                        {/each}
                        {#if timing.topSpeed}
                          <td class="num" class:best={lap.top_speed_m_s === timing.topSpeed.speed}>
                            {lap.top_speed_m_s === undefined
                              ? '–'
                              : formatSpeed(speedOf(lap.top_speed_m_s, entry.scale))}
                          </td>
                        {/if}
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
            {/if}
          {/each}
        </div>
      {/if}

      {#if withPits}
        <h3>{t('pits.title')}</h3>
        <div class="table-frame compact fit">
          <table>
            <tbody>
              {#each result.entries as entry (entry.position)}
                {#each entry.pit_stops ?? [] as stop, index (index)}
                  <tr>
                    <td class="num muted">{formatLogClock(stop.at_s)}</td>
                    <td class="num muted">{stop.lap}</td>
                    <td>
                      {t('results.pit_stop', {
                        name: entryName(entry) ?? `${t('results.column.lane')} ${entry.lane}`,
                        number: index + 1,
                        duration: formatSeconds(stop.stood_s),
                      })}
                    </td>
                  </tr>
                {/each}
              {/each}
            </tbody>
          </table>
        </div>
      {/if}

      {#if printed.length > 0}
        <h3>{t('results.events')}</h3>
        <div class="table-frame compact fit">
          <table>
            <tbody>
              {#each printed as event, index (index)}
                <tr>
                  <td class="num muted">{formatLogClock(event.at_s)}</td>
                  <td class="num muted">{event.lap > 0 ? event.lap : ''}</td>
                  <td>
                    {eventLabel(
                      event,
                      nameOf,
                      t,
                      open?.result.penalties,
                      open?.result.corrections,
                      teamDrivers(open?.result.entries ?? []),
                    )}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </article>
  {:else if editor === null}
    <section class="list-page">
      <h2>{t('results.title')}</h2>
      <DataTable
        {rows}
        {columns}
        key={(row) => row.id}
        {t}
        label={t('results.title')}
        empty={loaded ? t('results.empty') : '…'}
      >
        {#snippet cell(result, column)}
          {#if column.id === 'title'}
            <a
              class="title"
              href={pageUrl('results', { kind: 'view', id: String(result.id) })}
              onclick={(event) => {
                event.preventDefault();
                onopen({ kind: 'view', id: String(result.id) });
              }}
            >
              {resultTitle(result, t)}
            </a>
          {:else if column.id === 'when'}
            <span class="muted">{formatWhen(result.ended_at, language)}</span>
          {:else if column.id === 'track'}
            {result.track.name}
          {:else if column.id === 'race_profile'}
            {raceProfileName(result, t)}
          {:else if column.id === 'winner'}
            {result.winner?.name ?? ''}
          {:else if column.id === 'entries'}
            {result.entries}
          {:else if column.id === 'actions' && mayDelete}
            <div class="row-actions">
              <IconButton
                icon={Trash}
                label={t('results.delete')}
                onclick={() => remove(result.id)}
              />
            </div>
          {/if}
        {/snippet}
      </DataTable>
    </section>
  {/if}
</section>

<style>
  .title {
    color: var(--accent);
    font-weight: 600;
    text-decoration: none;
  }

  .title:hover {
    text-decoration: underline;
  }

  .results {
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

  .error {
    color: var(--fuel-empty);
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.2rem 1rem;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 0;
  }

  .laps {
    display: flex;
    flex-wrap: wrap;
    gap: 1rem;
    align-items: flex-start;
  }

  .penalty-table tr.revoked .what {
    text-decoration: line-through;
    color: var(--muted);
  }

  .give-penalty {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    margin-top: 0.5rem;
  }

  .give-penalty .amount input {
    width: 5em;
  }

  tr.best td,
  td.best {
    color: var(--fastest);
    font-weight: 700;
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
