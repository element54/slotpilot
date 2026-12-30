<script lang="ts">
  import { shownName } from './lib/driverNames';
  import LapsCount from './LapsCount.svelte';
  import { resultMetreLapDigits } from './lib/metreLaps';
  import HelpTip from './HelpTip.svelte';
  import { untrack } from 'svelte';
  import { confirmDialog } from './lib/confirm';
  import { Latest } from './lib/latest';
  import { deleteChoice } from './lib/deleteQuestion';
  import { entryLabel, entryOrLane, lapsPerDriver, winnerLabel } from './lib/teams';
  import {
    ApiError,
    resultExportUrl,
    resultTimingUrl,
    type Api,
    type ResultSummary,
    type ResultEntry,
    type Role,
    type SavedResult,
    type Series,
    type PrintSettings,
    failureText,
  } from './lib/api';
  import { loadPrintSettings, printTrackLogo, printoutLogos } from './lib/printLogo';
  import PrintHeader from './PrintHeader.svelte';
  import { appearance } from './lib/appearance/state.svelte';
  import { titleOf } from './lib/raceDay';
  import { roundLabel, slotOf } from './lib/series';
  import { labelText, type Language, type MessageKey, type Params } from './lib/i18n';
  import { laneNumber } from './lib/lanes';
  import { limits } from './lib/limits';
  import { can } from './lib/permissions';
  import { pageUrl, type Editor, dayUrl, seriesUrl } from './lib/menu';
  import type { Column } from './lib/table';
  import DataTable from './DataTable.svelte';
  import ImportedMark from './ImportedMark.svelte';
  import IconButton from './IconButton.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import { hasTiming, speedOf, timingSummary } from './lib/timing';
  import { formatSpeed } from './lib/views/speed';
  import {
    groupRuns,
    bestReaction,
    formatReaction,
    formatStartGap,
    hasReactions,
    hasStartGaps,
    lapsByRun,
    markedLapTimes,
    missedFinish,
    resultLength,
    resultTitle,
    raceProfileName,
    runChoices,
    runTitle,
    runsLabel,
    eventRun,
  } from './lib/results';
  import { knockedOutText } from './lib/knockout';
  import { formatSeconds, formatSpread, formatWhen } from './lib/format';
  import { formatLogClock, logUrl, printedEvents } from './lib/eventLog';
  import { giverText } from './lib/commandLog';
  import { analysisUrl, entryOn, eventLabel } from './lib/analysis';
  import {
    catalogOf,
    replacementOf,
    resultPenaltyKinds,
    resultPenaltyOf,
    resultPenaltyText,
  } from './lib/penalties';
  import type { Correction, Penalty } from './lib/protocol';
  import PenaltyForm from './PenaltyForm.svelte';
  import CorrectionForm from './CorrectionForm.svelte';
  import RevocableList from './RevocableList.svelte';
  import OverallAfterChange from './OverallAfterChange.svelte';
  import { correctionText, resultCorrectable, revocableResultCorrections } from './lib/corrections';
  import CertificatesPage from './CertificatesPage.svelte';
  import BracketTree from './BracketTree.svelte';
  import OffPaceMark from './OffPaceMark.svelte';
  import { bracketColumns, placeText, savedBracket } from './lib/bracket';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Award from '@lucide/svelte/icons/award';
  import ChartLine from '@lucide/svelte/icons/chart-line';
  import FileBraces from '@lucide/svelte/icons/file-braces';
  import FileSpreadsheet from '@lucide/svelte/icons/file-spreadsheet';
  import Printer from '@lucide/svelte/icons/printer';
  import ScrollText from '@lucide/svelte/icons/scroll-text';
  import Trash from '@lucide/svelte/icons/trash';
  import Plus from '@lucide/svelte/icons/plus';
  import Check from '@lucide/svelte/icons/check';
  import X from '@lucide/svelte/icons/x';
  import Tv from '@lucide/svelte/icons/tv';
  import MonitorPlay from '@lucide/svelte/icons/monitor-play';
  import CalendarDays from '@lucide/svelte/icons/calendar-days';
  import type { ClientMessage } from './lib/protocol';
  import { replayEntries, type ViewId } from './lib/views/directory';
  import { replayViewUrl } from './lib/views/route';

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
    /** Whether race control may play a saved run on every display now: no
     * run under way. */
    replayAllowed?: boolean;
    /** Sends a command of race control (the replay on every display). */
    send?: (message: ClientMessage) => void;
    /** Called when a run was renamed, which may be the run under way. */
    onrunnamed?: () => void;
  }

  let {
    api,
    t,
    language,
    role,
    onloginchange,
    editor,
    onopen,
    onclose,
    replayAllowed = false,
    send = () => {},
    onrunnamed = () => {},
  }: Props = $props();

  /** The view a saved run is replayed in on a display alone: one with
   * lanes, the first of them at first. */
  let replayView = $state<ViewId>(replayEntries()[0].id);

  let list = $state<ResultSummary[]>([]);
  /** The result read last. */
  let read = $state<SavedResult | null>(null);
  /** The result shown, once read: only the one the address names, never the
   * one before. Between its page and its certificates it stays. */
  const open = $derived(
    read !== null &&
      (editor?.kind === 'view' || editor?.kind === 'certificates') &&
      read.id === Number(editor.id)
      ? read
      : null,
  );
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
    {
      id: 'title',
      label: t('results.column.run'),
      text: (row) => resultTitle(row, t, row.name),
    },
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
      sort: (row) => winnerLabel(row, t),
      text: (row) => winnerLabel(row, t),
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
  /** What stands for an entry in the captions: the lane if nobody was
   * assigned to it, in an imported result that the driver is unknown. */
  const captionOf = (entry: ResultEntry) =>
    entryOrLane(
      entry,
      `${t('results.column.lane')} ${entry.lane ?? ''}`,
      open?.data_import != null,
      t,
    );
  const nameOf = (lane: number, run?: number) => {
    const entry = entryOn(open?.result.entries ?? [], lane, run);
    return entry ? captionOf(entry) : laneNumber(t, lane + 1);
  };
  const mayDelete = $derived(can(role, 'delete_results'));
  const mayName = $derived(can(role, 'name_runs'));
  const mayPenalize = $derived(can(role, 'give_penalties'));
  const mayCorrect = $derived(can(role, 'correct_laps'));

  /** Who may get a penalty or a correction: the entries by index. */
  const entryTargets = $derived(
    (open?.result.entries ?? []).map((entry, index, entries) => {
      const name = captionOf(entry);
      // Drivers of the same name without a birth date: the place tells.
      const shared = entries.filter((other) => captionOf(other) === name).length > 1;
      return { id: index, label: shared ? `${name} (${entry.position}.)` : name };
    }),
  );
  const kinds = $derived(open ? resultPenaltyKinds(open.result.kind) : []);
  /** The catalog and stop-and-go replacement of the result's race profile,
   * as it is now; none if it is gone or the result had none. */
  let catalog = $state<{ name: string; penalty: Penalty }[]>([]);
  let replacement = $state(20);
  /** Whether the race profile was asked for; no penalty is given before,
   * as the replacement is not known yet. */
  let profileRead = $state(false);
  const profileId = $derived(open?.result.race_profile.id ?? '');
  $effect(() => {
    const id = profileId;
    catalog = [];
    replacement = 20;
    profileRead = false;
    if (id === '' || !mayPenalize) {
      profileRead = true;
      return;
    }
    // Only for the result still shown: another one's may answer later.
    let current = true;
    api
      .race(id)
      .then((profile) => {
        if (!current) return;
        catalog = catalogOf(profile.profile);
        replacement = replacementOf(profile.profile);
      })
      .catch(() => {
        // The race profile is gone: free penalties only.
      })
      .finally(() => {
        if (current) profileRead = true;
      });
    return () => {
      current = false;
    };
  });

  /** Shows the result `id` changed as `changed` if it is still the one
   * shown: another one may have been opened meanwhile. */
  function showChanged(id: number, changed: SavedResult) {
    if (read?.id === id) read = changed;
  }
  /** Whether a penalty or a correction was the last change, so that what
   * it did to the overall result is said there. */
  let changedIn = $state<'penalties' | 'corrections'>('penalties');

  /** The runs of a qualifying by turns that entry `index` drove in. */
  const runsOf = (index: number) =>
    open ? runChoices(open.result, open.result.entries[index], t) : [];
  /** In which run of a qualifying something was given, for its line. */
  const inRun = (run: number | undefined) =>
    run === undefined ? [] : [runTitle(open?.result.entries ?? [], run, t)];

  async function givePenalty(index: number, given: Penalty, name: string | null, run?: number) {
    const entry = open?.result.entries[index];
    const penalty = resultPenaltyOf(given, replacement);
    if (!open || !entry || penalty === null) return;
    const id = open.id;
    changedIn = 'penalties';
    error = null;
    try {
      showChanged(
        id,
        await api.givePenalty(id, {
          lane: entry.lane,
          driver: entry.driver?.id ?? null,
          penalty,
          ...(name === null ? {} : { name }),
          ...(run === undefined ? {} : { run }),
        }),
      );
    } catch (problem) {
      failed(problem);
    }
  }

  const penaltyItems = $derived(
    (open?.result.penalties ?? []).map((given) => ({
      id: given.id,
      who:
        (given.driver && shownName(given.driver)) ??
        (given.lane === null ? '' : nameOf(given.lane - 1, given.run)),
      what: resultPenaltyText(given.penalty, t) + (given.name ? ` · ${given.name}` : ''),
      meta: [
        ...inRun(given.run),
        given.at_s === null ? t('results.penalty_after') : t('penalties.lap', { lap: given.lap }),
        ...(given.source === 'race_control' ? [] : [t(`penalties.source.${given.source}`)]),
        ...(given.status === 'active' ? [] : [t(`penalties.status.${given.status}`)]),
      ].join(' · '),
      struck: given.status === 'revoked',
      revocable: mayPenalize && given.status !== 'revoked',
    })),
  );

  async function revokePenalty(id: number) {
    if (!open) return;
    const result = open.id;
    if (!(await confirmDialog(t, t('penalties.confirm_revoke')))) return;
    changedIn = 'penalties';
    error = null;
    try {
      showChanged(result, await api.revokePenalty(result, id));
    } catch (problem) {
      failed(problem);
    }
  }

  const correctable = $derived(open !== null && resultCorrectable(open.result.kind));
  const revocableCorrections = $derived(revocableResultCorrections(open?.result.corrections ?? []));
  const correctionItems = $derived(
    (open?.result.corrections ?? []).map((made) => ({
      id: made.id,
      who:
        (made.driver && shownName(made.driver)) ??
        (made.lane === null ? '' : nameOf(made.lane - 1, made.run)),
      what: correctionText(made.correction, t),
      meta: [
        ...inRun(made.run),
        made.at_s === null ? t('results.penalty_after') : formatLogClock(made.at_s),
        ...(made.revoked ? [t('corrections.revoked')] : []),
      ].join(' · '),
      struck: made.revoked,
      revocable: mayCorrect && revocableCorrections.has(made.id),
    })),
  );

  async function correct(index: number, correction: Correction, run?: number) {
    const entry = open?.result.entries[index];
    if (!open || !entry) return;
    const id = open.id;
    changedIn = 'corrections';
    error = null;
    try {
      showChanged(
        id,
        await api.correct(id, {
          lane: entry.lane,
          driver: entry.driver?.id ?? null,
          correction,
          ...(run === undefined ? {} : { run }),
        }),
      );
    } catch (problem) {
      failed(problem);
    }
  }

  async function revokeCorrection(id: number) {
    if (!open) return;
    const result = open.id;
    if (!(await confirmDialog(t, t('corrections.confirm_revoke')))) return;
    changedIn = 'corrections';
    error = null;
    try {
      showChanged(result, await api.revokeCorrection(result, id));
    } catch (problem) {
      failed(problem);
    }
  }

  function failed(problem: unknown) {
    error = failureText(problem, t, onloginchange);
  }

  // Series: where the result is assigned, and assigning it to an open
  // series (race control), into a round chosen or the next open one.
  const mayAssign = $derived(can(role, 'manage_series'));
  const slot = $derived(open === null ? null : slotOf(open.result));
  let openSeries = $state<Series[]>([]);
  let assignSeries = $state('');
  let assignRound = $state('');
  $effect(() => {
    if (!mayAssign || slot === null) return;
    api.seriesList().then(
      (found) => {
        openSeries = found.filter((series) => !series.closed);
        if (!openSeries.some((series) => String(series.id) === assignSeries)) {
          assignSeries = openSeries[0] ? String(openSeries[0].id) : '';
          assignRound = '';
        }
      },
      () => (openSeries = []),
    );
  });
  const roundsToAssign = $derived(
    openSeries.find((series) => String(series.id) === assignSeries)?.rounds ?? [],
  );

  async function assign() {
    if (!open || assignSeries === '') return;
    const [id, series] = [open.id, Number(assignSeries)];
    const round = assignRound === '' ? null : Number(assignRound);
    error = null;
    try {
      await api.assignToSeries(series, id, round);
      showChanged(id, await api.result(id));
    } catch (problem) {
      failed(problem);
    }
  }

  /** What the race day a result was driven on is called. */
  function dayOfResult({ evening }: SavedResult): string {
    return titleOf(evening?.name ?? '', evening?.series, t);
  }

  async function unassign(series: number) {
    if (!open) return;
    const id = open.id;
    error = null;
    try {
      await api.unassignFromSeries(series, id);
      showChanged(id, await api.result(id));
    } catch (problem) {
      failed(problem);
    }
  }

  // The name of the result's run, which all its results share: as the
  // field shows it, again when another result comes or after a save.
  let runName = $state('');
  $effect(() => {
    runName = open?.name ?? '';
  });
  const nameChanged = $derived(open !== null && runName.trim() !== (open.name ?? ''));

  async function saveName(event: SubmitEvent) {
    event.preventDefault();
    if (!open) return;
    const id = open.id;
    error = null;
    try {
      const named = await api.setRunName(open.run, runName.trim() || null);
      onrunnamed();
      if (read?.id === id) read = { ...read, name: named.name };
      void load();
    } catch (problem) {
      failed(problem);
    }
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
   * does not exist. The result already shown stays, e.g. when its
   * certificates open: clearing it while the page switches would leave
   * the page blank. */
  const shown = new Latest();

  async function show(id: string) {
    const number = Number(id);
    if (untrack(() => read?.id) === number) return;
    const latest = shown.begin();
    error = null;
    read = null;
    try {
      if (!Number.isInteger(number)) throw new ApiError('unknown_result');
      const result = await api.result(number);
      if (latest()) read = result;
    } catch (problem) {
      if (!latest()) return;
      failed(problem);
      onclose();
    }
  }

  $effect(() => {
    if (editor?.kind === 'view' || editor?.kind === 'certificates') void show(editor.id);
    else {
      shown.drop();
      read = null;
    }
  });

  /** Where the logos of printouts are served, read again for every result
   * shown; `null` while not known. */
  let printSettings = $state<PrintSettings | null>(null);
  const shownId = $derived(open?.id ?? null);
  $effect(() => {
    if (shownId === null) return;
    void loadPrintSettings(api).then((settings) => (printSettings = settings));
  });

  async function remove(id: number) {
    if (!(await confirmDialog(t, t('results.confirm_delete'), deleteChoice(t)))) return;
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
</script>

<section class="results">
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if open && editor?.kind === 'certificates'}
    <CertificatesPage
      {api}
      {t}
      {language}
      {role}
      saved={open}
      onsaved={(next) => showChanged(next.id, next)}
      onback={() => onopen({ kind: 'view', id: String(open!.id) })}
      onfailed={failed}
    />
  {:else if open}
    {@const result = open.result}
    {@const metreDigits = resultMetreLapDigits(result)}
    {@const overall = result.kind === 'meeting'}
    {@const withPits = !overall && result.entries.some((e) => (e.pit_stops ?? []).length > 0)}
    {@const withTires = result.entries.some((e) => e.tires !== undefined)}
    {@const tireWear = result.gauges?.tires?.wear !== false}
    {@const rain = result.rain ?? []}
    {@const consistency = open.consistency}
    {@const raceSpread = consistency.some((c) => c.race_spread_s !== null)}
    {@const startGaps = hasStartGaps(result.entries)}
    {@const reactions = hasReactions(result.entries)}
    {@const fastestReaction = bestReaction(result.entries)}
    {@const knockout = result.ranking === 'knockout'}
    {@const saved = savedBracket(result, (driver) => {
      const entry = result.entries.find((e) => e.driver?.id === driver);
      return entry ? entryLabel(entry, t) : '–';
    })}
    {#if open.evening}
      <p class="of-evening no-print">
        <CalendarDays />{t('results.of_evening')}
        <a class="title" href={dayUrl(open.evening.id)}>
          {dayOfResult(open)}
        </a>
      </p>
    {/if}
    <div class="actions no-print">
      <button onclick={onclose}><ArrowLeft />{t('results.back')}</button>
      <button onclick={() => window.print()}><Printer />{t('results.print')}</button>
      <a
        class="button"
        href={pageUrl('results', { kind: 'certificates', id: String(open.id) })}
        onclick={(event) => {
          event.preventDefault();
          onopen({ kind: 'certificates', id: String(open!.id) });
        }}
      >
        <Award />{t('results.certificates')}
      </a>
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
      <span class="replay" role="group" aria-label={t('replay.badge')}>
        {#if can(role, 'replay_all')}
          <button
            disabled={!replayAllowed}
            title={replayAllowed ? undefined : t('replay.busy')}
            onclick={() => send({ type: 'replay_start', result: open!.id })}
          >
            <MonitorPlay />{t('replay.on_all')}
          </button>
        {/if}
        <select bind:value={replayView} aria-label={t('replay.design')}>
          {#each replayEntries() as entry (entry.id)}
            <option value={entry.id}>{labelText(entry.names.title, t, language)}</option>
          {/each}
        </select>
        <a class="button" href={replayViewUrl(replayView, open.id)} target="_blank">
          <Tv />{t('replay.in_view')}
        </a>
        <HelpTip {t} topic={t('replay.badge')} text={t('replay.help')} />
      </span>
      {#if mayDelete}
        <button class="danger" onclick={() => remove(open!.id)}>
          <Trash />{t('results.delete')}
        </button>
      {/if}
    </div>

    <article class="sheet">
      <PrintHeader
        {t}
        logos={printoutLogos(
          printSettings,
          printTrackLogo(printSettings, open),
          appearance.logo('display', 'light'),
        )}
      />
      <h2>
        {resultTitle(result, t, open.name)}
        {#if open.data_import != null}
          <span class="no-print">
            <ImportedMark number={open.data_import} {role} {t} />
          </span>
        {/if}
      </h2>
      <dl class="facts">
        <dt>{t('results.when')}</dt>
        <dd>{formatWhen(result.started_at, language)} – {formatWhen(result.ended_at, language)}</dd>
        <dt>{t('results.track')}</dt>
        <dd>{result.track.name}</dd>
        <!-- An imported result has none. -->
        {#if raceProfileName(result, t) !== '' || result.length}
          <dt>{t('results.race_profile')}</dt>
          <dd>
            {raceProfileName(result, t)}
            {#if result.length}· {resultLength(result.length, t)}{/if}
            {#if knockout}· {t('results.knockout')}{/if}
          </dd>
        {/if}
        {#if open.series.length > 0}
          <dt>{t('series.assigned')}</dt>
          <dd>
            {#each open.series as held (held.series)}
              <span class="assignment">
                <a class="title" href={seriesUrl(held.series)}>
                  {t('series.round_in', {
                    series: held.series_name,
                    round:
                      held.round_name || t('series.round_number', { number: held.round_number }),
                  })}
                </a>
                {#if held.slot === 'qualifying'}({t('series.qualifying_result')}){/if}
                {#if mayAssign && !held.closed}
                  <IconButton
                    icon={X}
                    label={t('series.unassign')}
                    onclick={() => unassign(held.series)}
                  />
                {/if}
              </span>
            {/each}
          </dd>
        {/if}
      </dl>
      {#if mayName}
        <form class="fields assign no-print" onsubmit={saveName}>
          <label>
            {t('results.run_name')}
            <input
              bind:value={runName}
              maxlength={limits.run_name_chars}
              placeholder={resultTitle(result, t)}
              aria-describedby="run-name-hint"
            />
          </label>
          <button type="submit" disabled={!nameChanged}><Check />{t('action.save')}</button>
          <span id="run-name-hint" class="hint">{t('results.run_name_hint')}</span>
        </form>
      {/if}
      {#if mayAssign && slot !== null}
        <div class="fields assign no-print">
          {#if openSeries.length === 0}
            <span class="muted">{t('series.assign_none')}</span>
          {:else}
            <label>
              {t('series.assign_to')}
              <select bind:value={assignSeries} onchange={() => (assignRound = '')}>
                {#each openSeries as series (series.id)}
                  <option value={String(series.id)}>{series.name}</option>
                {/each}
              </select>
            </label>
            <label>
              {t('series.setup_round')}
              <select bind:value={assignRound}>
                <option value="">{t('series.next_open_round')}</option>
                {#each roundsToAssign as round, index (round.id)}
                  <option value={String(round.id)}>{roundLabel(round, index, t)}</option>
                {/each}
              </select>
            </label>
            <button onclick={assign}><Plus />{t('series.assign')}</button>
          {/if}
        </div>
      {/if}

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
              {#if startGaps}
                <th class="num">
                  {t('results.start_gap')}<HelpTip
                    {t}
                    topic={t('results.start_gap')}
                    text={t('results.start_gap_hint')}
                  />
                </th>
              {/if}
              {#if reactions}
                <th class="num">
                  {t('results.reaction')}<HelpTip
                    {t}
                    topic={t('results.reaction')}
                    text={t('results.reaction_hint')}
                  />
                </th>
              {/if}
              {#if withPits}<th class="num">{t('results.column.pit_stops')}</th>{/if}
              {#if raceSpread}<th class="num">{t('results.column.race_spread')}</th>{/if}
              {#if knockout}<th class="num">{t('results.knocked_out')}</th>{/if}
              <th class="num">
                {t('results.column.consistency')}<HelpTip
                  {t}
                  topic={t('results.column.consistency')}
                  text={t('results.consistency_hint')}
                />
              </th>
            </tr>
          </thead>
          <tbody>
            {#each result.entries as entry, index (entry.position)}
              {@const rating = consistency[index]}
              <tr>
                <td class="num">
                  {entry.shared_place
                    ? placeText(entry.shared_place.from, entry.shared_place.to)
                    : entry.position}
                </td>
                {#if !overall}<td class="num">{entry.lane ?? ''}</td>{/if}
                <td>
                  {entryLabel(entry, t)}
                  {#if entry.disqualified}
                    <span class="muted">({t('penalty.badge.disqualified')})</span>
                  {:else if missedFinish(result, entry)}
                    <span class="muted">({t('results.not_finished')})</span>
                  {/if}
                  {#if entry.team}
                    <div class="muted">
                      {lapsPerDriver(entry)
                        .map((row) =>
                          t('results.team_laps', { name: shownName(row.driver), laps: row.laps }),
                        )
                        .join(' · ')}
                    </div>
                  {/if}
                </td>
                <td>{entry.car?.name ?? ''}</td>
                {#if overall}<td class="num">{entry.heats ?? ''}</td>{/if}
                <td class="num">
                  <LapsCount
                    laps={entry.laps}
                    metreLap={entry.metre_lap}
                    digits={metreDigits}
                    {t}
                  />
                  {#if entry.laps_deducted}
                    <span class="muted">
                      ({t('penalty.badge.laps', { count: entry.laps_deducted })})
                    </span>
                  {/if}
                </td>
                <td class="num">{entry.time_s === null ? '–' : formatSeconds(entry.time_s)}</td>
                <td class="num">{formatSeconds(entry.best_lap_s)}</td>
                <td class="num">{entry.penalty_s > 0 ? formatSeconds(entry.penalty_s) : ''}</td>
                {#if startGaps}
                  <td class="num">{formatStartGap(entry.start_gap_s)}</td>
                {/if}
                {#if reactions}
                  <td
                    class="num"
                    class:best={entry.reaction_s !== undefined &&
                      entry.reaction_s === fastestReaction}
                  >
                    {formatReaction(entry.reaction_s)}
                  </td>
                {/if}
                {#if withPits}
                  <td class="num" title={pitTitle(entry)}>{(entry.pit_stops ?? []).length}</td>
                {/if}
                {#if raceSpread}<td class="num">{formatSpread(rating?.race_spread_s)}</td>{/if}
                {#if knockout}<td class="num">{knockedOutText(entry.knocked_out, t)}</td>{/if}
                <td class="num">
                  {formatSpread(rating?.spread_s)}
                  {#if rating && rating.left_out > 0}
                    <div class="muted left-out">
                      {t('results.left_out', { count: rating.left_out })}
                    </div>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>

      {#if saved}
        <h3>{t('meeting.round.bracket')}</h3>
        <BracketTree columns={bracketColumns(saved.rounds, saved.duels)} {t} />
      {/if}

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
                  <td>{entryLabel(standing, t)}</td>
                  <td class="num">{standing.heats ?? ''}</td>
                  <td class="num">
                    <LapsCount
                      laps={standing.laps}
                      metreLap={standing.metre_lap}
                      digits={metreDigits}
                      {t}
                    />
                  </td>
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
        <h3 class:no-print={penaltyItems.length === 0}>{t('penalties.title')}</h3>
        <div class="stack">
          <RevocableList
            items={penaltyItems}
            revokeLabel={t('penalties.revoke')}
            onrevoke={revokePenalty}
          />
          {#if open.overall && changedIn === 'penalties'}
            <OverallAfterChange overall={open.overall} {onopen} {t} />
          {/if}
          {#if overall && mayPenalize}
            <p class="hint no-print">{t('results.overall_changes_hint')}</p>
          {/if}
          {#if mayPenalize && kinds.length > 0}
            <PenaltyForm
              targets={entryTargets}
              {runsOf}
              {kinds}
              {catalog}
              bind:replacement
              disabled={!profileRead}
              {t}
              ongive={givePenalty}
            />
          {/if}
        </div>
      {/if}

      {#if (result.corrections ?? []).length > 0 || (mayCorrect && correctable)}
        <h3 class:no-print={correctionItems.length === 0}>{t('corrections.title')}</h3>
        <div class="stack">
          <RevocableList
            items={correctionItems}
            revokeLabel={t('corrections.revoke')}
            onrevoke={revokeCorrection}
          />
          {#if open.overall && changedIn === 'corrections'}
            <OverallAfterChange overall={open.overall} {onopen} {t} />
          {/if}
          {#if mayCorrect && correctable}
            <CorrectionForm targets={entryTargets} {runsOf} {t} oncorrect={correct} />
          {/if}
        </div>
      {/if}

      {#if !overall && result.entries.some((entry) => entry.lap_times_s.length > 0)}
        <h3>{t('results.lap_times')}</h3>
        <div class="laps">
          {#each result.entries as entry (entry.position)}
            {@const laps = markedLapTimes(entry.lap_times_s, entry.laps_off_pace)}
            {#if laps.length > 0}
              <div class="table-frame compact fit">
                <table>
                  <caption>
                    {entry.position}. {captionOf(entry)}
                  </caption>
                  <tbody>
                    {#each lapsByRun(result, entry, t) as run (run.title)}
                      {#if run.title}
                        <tr><th colspan="2">{run.title}</th></tr>
                      {/if}
                      {#each laps.slice(run.first - 1, run.first - 1 + run.laps) as lap (lap.lap)}
                        <tr class:best={lap.best}>
                          <td class="num muted">{lap.lap - run.first + 1}</td>
                          <td class="num">
                            {formatSeconds(lap.time)}{#if lap.offPace}<OffPaceMark {t} />{/if}
                          </td>
                        </tr>
                      {/each}
                    {/each}
                  </tbody>
                </table>
              </div>
            {/if}
          {/each}
        </div>
        {#if result.entries.some((entry) => (entry.laps_off_pace ?? []).length > 0)}
          <p class="muted">{t('laps.off_pace_note')}</p>
        {/if}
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
                    {entry.position}. {captionOf(entry)}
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
                        <td class="num muted">
                          {lap.lap}{#if entry.laps_off_pace?.includes(lap.lap)}<OffPaceMark
                              {t}
                            />{/if}
                        </td>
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
                        name: captionOf(entry),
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

      {#if withTires || rain.length > 0}
        <h3>{t('results.tires_and_rain')}</h3>
        {#if rain.length > 0}
          <p>
            {t('results.rain')}:
            {rain
              .map((phase) =>
                phase.to_s === null
                  ? t('results.rain_until_end', { from: formatLogClock(phase.from_s) })
                  : t('results.rain_phase', {
                      from: formatLogClock(phase.from_s),
                      to: formatLogClock(phase.to_s),
                    }),
              )
              .join(', ')}
          </p>
        {/if}
        {#if withTires}
          <div class="table-frame compact fit">
            <table>
              <thead>
                <tr>
                  <th>{t('results.column.driver')}</th>
                  <th class="num">{t('results.tire_changes')}</th>
                  <th class="num">{t('results.tire_penalty')}</th>
                  {#if tireWear}<th class="num">{t('results.worn_laps')}</th>{/if}
                  <th class="num">{t('results.wrong_tire_laps')}</th>
                </tr>
              </thead>
              <tbody>
                {#each result.entries as entry (entry.position)}
                  {#if entry.tires}
                    <tr>
                      <td>{captionOf(entry)}</td>
                      <td
                        class="num"
                        title={(entry.tires.changes ?? [])
                          .map(
                            (change) =>
                              `${formatLogClock(change.at_s)} ${t(change.tires === 'rain' ? 'tires.rain' : 'tires.slick')}`,
                          )
                          .join(', ')}
                      >
                        {(entry.tires.changes ?? []).length}
                      </td>
                      <td class="num">
                        {entry.tires.penalty_s > 0 ? formatSeconds(entry.tires.penalty_s) : ''}
                      </td>
                      {#if tireWear}<td class="num">{entry.tires.worn_laps || ''}</td>{/if}
                      <td class="num">{entry.tires.wrong_type_laps || ''}</td>
                    </tr>
                  {/if}
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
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
                  {#if open && runsLabel(open.result)}
                    <td class="muted">{eventRun(open.result, event, t)}</td>
                  {/if}
                  <td>
                    {eventLabel(
                      event,
                      nameOf,
                      t,
                      open?.result.penalties,
                      open?.result.corrections,
                      open?.result.entries ?? [],
                    )}
                  </td>
                  <td class="muted">{giverText(event.by, t)}</td>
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
        empty={t('results.empty')}
        loading={!loaded && error === null}
        rowOpen={(result) => onopen({ kind: 'view', id: String(result.id) })}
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
              {resultTitle(result, t, result.name)}
            </a>
            {#if result.data_import != null}
              <ImportedMark number={result.data_import} {role} {t} />
            {/if}
          {:else if column.id === 'when'}
            <span class="muted">{formatWhen(result.ended_at, language)}</span>
          {:else if column.id === 'track'}
            {result.track.name}
          {:else if column.id === 'race_profile'}
            {raceProfileName(result, t)}
          {:else if column.id === 'winner'}
            {winnerLabel(result, t)}
          {:else if column.id === 'entries'}
            {result.entries}
          {:else if column.id === 'actions'}
            <div class="row-actions">
              <IconButton
                icon={Award}
                label={t('results.certificates')}
                onclick={() => onopen({ kind: 'certificates', id: String(result.id) })}
              />
              {#if mayDelete}
                <DeleteButton label={t('results.delete')} onclick={() => remove(result.id)} />
              {/if}
            </div>
          {/if}
        {/snippet}
      </DataTable>
    </section>
  {/if}
</section>

<style>
  .results {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .of-evening {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
    margin: 0;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .danger {
    margin-left: auto;
  }

  .replay {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }

  /* The facts keep the space a plain list has around it. */
  .sheet > dl {
    margin-block: 1em;
  }

  .assignment {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-right: 1rem;
  }

  .assign {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 0.5rem 1rem;
    margin-bottom: 1em;
  }

  .laps {
    display: flex;
    flex-wrap: wrap;
    gap: 1rem;
    align-items: flex-start;
  }

  .stack {
    display: flex;
    flex-direction: column;
    gap: 10px;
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
      /* So that the widest one, with cars and times, fits on the paper. */
      font-size: 0.88em;
    }

    .left-out {
      white-space: normal;
    }

    /* A heading goes to the new page with what it is above. */
    .sheet h3 {
      break-after: avoid;
    }
  }
</style>
