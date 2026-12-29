<script lang="ts">
  // The lap log, for race control and administrators: every lap driven on
  // the track, also of runs thrown away and without a run, newest first in
  // pages, with the totals of those the filter lets through; on a second
  // tab the passes that did not count, with hints what may be wrong with a
  // lane. Administrators delete a period here (LapLogDelete.svelte).
  import DataTable from './DataTable.svelte';
  import HelpTip from './HelpTip.svelte';
  import LapLogDelete from './LapLogDelete.svelte';
  import Tabs from './Tabs.svelte';
  import {
    failureText,
    lapsExportUrl,
    type Api,
    type Car,
    type Driver,
    type LanePasses,
    type LapProfile,
    type LapRange,
    type LapsSummary,
    type LoggedLap,
    type Role,
  } from './lib/api';
  import { shownName } from './lib/driverNames';
  import { formatClock, formatLapTime, formatNumber } from './lib/format';
  import { localNumber, type Language, type MessageKey, type Params } from './lib/i18n';
  import { laneNumber } from './lib/lanes';
  import {
    distanceText,
    lapKinds,
    lapKindText,
    lapOrigins,
    lapRange,
    lapRunText,
    lapStates,
    lapTabs,
    noLapFilter,
    reasonText,
    trackNames,
    UNKNOWN_DRIVER,
    type LapFilter,
    type LapTab,
  } from './lib/lapLog';
  import { limits } from './lib/limits';
  import { pageUrl } from './lib/menu';
  import { can } from './lib/permissions';
  import { periods } from './lib/statistics';
  import type { Column } from './lib/table';
  import FileSpreadsheet from '@lucide/svelte/icons/file-spreadsheet';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    role: Role | null;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, language, role, onloginchange }: Props = $props();

  const fieldId = $props.id();
  let tab = $state<LapTab>('laps');
  let filter = $state<LapFilter>({ ...noLapFilter });
  /** Counted up to read everything again. */
  let round = $state(0);

  let laps = $state.raw<LoggedLap[]>([]);
  let older = $state<string | null>(null);
  let summary = $state.raw<LapsSummary | null>(null);
  let passes = $state.raw<LanePasses[]>([]);
  let loading = $state(true);
  let loadingOlder = $state(false);
  let error = $state<string | null>(null);

  /** What the filters offer; without them they offer less. */
  let tracks = $state.raw<LapProfile[]>([]);
  let drivers = $state.raw<Driver[]>([]);
  let cars = $state.raw<Car[]>([]);

  const range = $derived.by(() => {
    void round;
    return lapRange(filter, new Date());
  });

  const failed = (problem: unknown) => {
    error = failureText(problem, t, onloginchange);
  };

  $effect(() => {
    void round;
    api.lapTracks().then((list) => (tracks = list), failed);
  });
  $effect(() => {
    api.drivers().then((list) => (drivers = list), failed);
    api.cars().then((list) => (cars = list), failed);
  });

  /** Reads what the tab open shows of `asked`. */
  async function read(asked: LapRange, shown: LapTab) {
    loading = true;
    error = null;
    try {
      if (shown === 'laps') {
        const [page, totals] = await Promise.all([api.laps(asked), api.lapTotals(asked)]);
        if (asked !== range) return;
        laps = page.laps;
        older = page.older;
        summary = totals;
      } else {
        const lanes = await api.uncountedPasses(asked);
        if (asked !== range) return;
        passes = lanes;
      }
    } catch (problem) {
      if (asked === range) failed(problem);
    } finally {
      if (asked === range) loading = false;
    }
  }

  $effect(() => void read(range, tab));

  async function loadOlder() {
    if (older === null) return;
    const [asked, from] = [range, older];
    loadingOlder = true;
    try {
      const page = await api.laps(asked, from);
      // Unless the list was read afresh in the meantime.
      if (asked === range && older === from) {
        laps = [...laps, ...page.laps];
        older = page.older;
      }
    } catch (problem) {
      failed(problem);
    } finally {
      loadingOlder = false;
    }
  }

  const when = (lap: LoggedLap) =>
    new Date(lap.ended_at).toLocaleString(language, {
      dateStyle: 'medium',
      timeStyle: lap.time_known ? 'medium' : 'short',
    });

  const names = $derived(trackNames(tracks));
  const trackOf = (id: string | null) =>
    id === null ? t('driver.unknown') : (names.get(id) ?? id);

  const lapColumns = $derived<Column<LoggedLap>[]>([
    { id: 'when', label: t('lap_log.when') },
    { id: 'run', label: t('lap_log.run') },
    { id: 'lane', label: t('lap_log.lane'), numeric: true },
    { id: 'driver', label: t('lap_log.driver') },
    { id: 'car', label: t('lap_log.car') },
    { id: 'number', label: t('lap_log.lap'), numeric: true },
    { id: 'time', label: t('lap_log.time'), numeric: true },
    { id: 'length', label: t('lap_log.length'), numeric: true },
    { id: 'state', label: t('lap_log.state') },
  ]);

  const passColumns = $derived<Column<LanePasses>[]>([
    { id: 'track', label: t('lap_log.track') },
    { id: 'lane', label: t('lap_log.lane') },
    { id: 'laps', label: t('lap_log.laps'), numeric: true },
    { id: 'passes', label: t('lap_log.passes'), numeric: true },
    { id: 'reasons', label: t('lap_log.reasons') },
    { id: 'hints', label: t('lap_log.hints') },
  ]);
</script>

<section class="list-page">
  <h2>{t('lap_log.title')}<HelpTip {t} text={t('lap_log.hint')} /></h2>
  <div class="fields filter">
    <label for="{fieldId}-period">
      {t('statistics.period')}
      <select id="{fieldId}-period" bind:value={filter.period}>
        {#each periods as period (period)}
          <option value={period}>{t(`statistics.period.${period}`)}</option>
        {/each}
      </select>
    </label>
    {#if filter.period === 'custom'}
      <label for="{fieldId}-from">
        {t('statistics.from')}
        <input
          id="{fieldId}-from"
          type="date"
          bind:value={filter.from}
          max={filter.to || undefined}
        />
      </label>
      <label for="{fieldId}-to">
        {t('statistics.to')}
        <input
          id="{fieldId}-to"
          type="date"
          bind:value={filter.to}
          min={filter.from || undefined}
        />
      </label>
    {/if}
    <label for="{fieldId}-track">
      {t('lap_log.track')}
      <select id="{fieldId}-track" bind:value={filter.track}>
        <option value="">{t('statistics.all_tracks')}</option>
        {#each tracks as track (track.id)}
          <option value={track.id}>{track.name}</option>
        {/each}
      </select>
    </label>
    <label for="{fieldId}-lane">
      {t('lap_log.lane')}
      <select id="{fieldId}-lane" bind:value={filter.lane}>
        <option value="">{t('statistics.all_lanes')}</option>
        {#each { length: limits.lanes }, lane (lane)}
          <option value={String(lane + 1)}>{laneNumber(t, lane + 1)}</option>
        {/each}
      </select>
    </label>
    <label for="{fieldId}-kind">
      {t('lap_log.run')}
      <select id="{fieldId}-kind" bind:value={filter.kind}>
        <option value="">{t('lap_log.all')}</option>
        {#each lapKinds as kind (kind)}
          <option value={kind}>{lapKindText(kind, t)}</option>
        {/each}
      </select>
    </label>
    {#if tab === 'laps'}
      <label for="{fieldId}-driver">
        {t('lap_log.driver')}
        <select id="{fieldId}-driver" bind:value={filter.driver}>
          <option value="">{t('lap_log.all')}</option>
          <option value={UNKNOWN_DRIVER}>{t('driver.unknown')}</option>
          {#each drivers as driver (driver.id)}
            <option value={String(driver.id)}>{shownName(driver)}</option>
          {/each}
        </select>
      </label>
      <label for="{fieldId}-car">
        {t('lap_log.car')}
        <select id="{fieldId}-car" bind:value={filter.car}>
          <option value="">{t('lap_log.all')}</option>
          {#each cars as car (car.id)}
            <option value={String(car.id)}>{car.name}</option>
          {/each}
        </select>
      </label>
      <label for="{fieldId}-state">
        {t('lap_log.state')}
        <select id="{fieldId}-state" bind:value={filter.state}>
          <option value="">{t('lap_log.all')}</option>
          {#each lapStates as state (state)}
            <option value={state}>{t(`lap_log.state.${state}`)}</option>
          {/each}
        </select>
      </label>
    {/if}
    <label for="{fieldId}-origin">
      {t('lap_log.origin')}
      <select id="{fieldId}-origin" bind:value={filter.origin}>
        <option value="">{t('lap_log.all')}</option>
        {#each lapOrigins as origin (origin)}
          <option value={origin}>{t(`lap_log.origin.${origin}`)}</option>
        {/each}
      </select>
    </label>
  </div>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  <Tabs
    tabs={lapTabs.map((id) => ({ id, label: t(`lap_log.tab.${id}`) }))}
    bind:selected={tab}
    label={t('lap_log.title')}
    id="lap-log"
  >
    {#if tab === 'laps'}
      <div class="laps">
        {#if summary}
          {@const { totals, deleted } = summary}
          <dl class="totals">
            <div>
              <dt>{t('lap_log.laps')}</dt>
              <dd>{formatNumber(totals.laps, language)}</dd>
            </div>
            <div>
              <dt>{t('lap_log.counted')}</dt>
              <dd>{formatNumber(totals.counted, language)}</dd>
            </div>
            <div>
              <dt>{t('lap_log.driven_time')}</dt>
              <dd>{formatClock(totals.time_ms, 'down')}</dd>
            </div>
            <div>
              <dt>{t('lap_log.distance')}</dt>
              <dd>{distanceText(totals.distance_mm, language)}</dd>
            </div>
          </dl>
          {#if totals.without_length > 0}
            <p class="hint">
              {t('lap_log.without_length', { count: localNumber(totals.without_length) })}
            </p>
          {/if}
          {#if deleted !== null && deleted.laps > 0}
            <p class="hint">
              {t('lap_log.deleted_too', {
                count: localNumber(deleted.laps),
                distance: distanceText(deleted.distance_mm, language),
              })}
            </p>
          {/if}
        {/if}
        <DataTable
          rows={laps}
          columns={lapColumns}
          key={(lap) => lap.id}
          {t}
          label={t('lap_log.title')}
          empty={error === null ? t('lap_log.empty') : ''}
          {loading}
          search={false}
        >
          {#snippet toolbar()}
            <button onclick={() => (round += 1)} disabled={loading}>
              <RefreshCw />{t('lap_log.refresh')}
            </button>
            <a class="button" href={lapsExportUrl(range)} download>
              <FileSpreadsheet />{t('results.export_csv')}
            </a>
          {/snippet}
          {#snippet cell(lap, column)}
            {#if column.id === 'when'}
              <span class="when">{when(lap)}</span>
              {#if !lap.time_known}
                <div class="muted">{t('lap_log.time_unknown')}</div>
              {/if}
            {:else if column.id === 'run'}
              {#if lap.result !== null}
                <a
                  class="title"
                  href={pageUrl('results', { kind: 'view', id: String(lap.result) })}
                >
                  {lapRunText(lap, t)}
                </a>
              {:else}
                {lapRunText(lap, t)}
              {/if}
              {#if lap.track}
                <div class="muted">{lap.track.name}</div>
              {/if}
            {:else if column.id === 'lane'}
              {lap.lane ?? '–'}
            {:else if column.id === 'driver'}
              {#if lap.driver}
                {lap.driver.name}
              {:else}
                <span class="muted">{t('driver.unknown')}</span>
              {/if}
              {#if lap.team}
                <div class="muted">{lap.team.name}</div>
              {/if}
            {:else if column.id === 'car'}
              {lap.car?.name ?? '–'}
            {:else if column.id === 'number'}
              {lap.laps > 1 ? t('lap_log.several', { count: lap.laps }) : (lap.number ?? '–')}
            {:else if column.id === 'time'}
              {formatLapTime(lap.time_ms)}
            {:else if column.id === 'length'}
              {lap.length_mm === null
                ? '–'
                : `${formatNumber(lap.length_mm / 1_000, language, 2)} m`}
            {:else}
              {t(`lap_log.state.${lap.state}`)}
              {#if lap.origin !== 'measured'}
                <div class="muted">{t(`lap_log.origin.${lap.origin}`)}</div>
              {/if}
              {#if lap.off_pace}
                <div class="muted" title={t('laps.off_pace')}>{t('lap_log.off_pace')}</div>
              {/if}
            {/if}
          {/snippet}
        </DataTable>
        {#if older !== null}
          <div>
            <button onclick={loadOlder} disabled={loadingOlder}>{t('command_log.older')}</button>
          </div>
        {/if}
      </div>
    {:else}
      <DataTable
        rows={passes}
        columns={passColumns}
        key={(lane) => `${lane.track} ${lane.lane}`}
        {t}
        label={t('lap_log.tab.passes')}
        empty={error === null ? t('lap_log.no_passes') : ''}
        {loading}
        search={false}
      >
        {#snippet cell(lane, column)}
          {#if column.id === 'track'}
            {trackOf(lane.track)}
          {:else if column.id === 'lane'}
            {lane.lane === null ? '–' : laneNumber(t, lane.lane)}
          {:else if column.id === 'laps'}
            {formatNumber(lane.laps, language)}
          {:else if column.id === 'passes'}
            {formatNumber(
              lane.reasons.reduce((sum, reason) => sum + reason.passes, 0),
              language,
            )}
          {:else if column.id === 'reasons'}
            <ul class="plain-list">
              {#each lane.reasons as { reason, passes } (reason)}
                <li>{reasonText(reason, t)}: {formatNumber(passes, language)}</li>
              {/each}
            </ul>
          {:else}
            {#each lane.hints as hint (hint)}
              <p class="lane-hint">
                {hint === 'bouncing_sensor'
                  ? t('lap_log.hint.bouncing_sensor')
                  : t('lap_log.hint.long_min_lap_time', { time: formatLapTime(lane.min_lap_ms) })}
              </p>
            {:else}
              –
            {/each}
          {/if}
        {/snippet}
      </DataTable>
    {/if}
  </Tabs>
  {#if can(role, 'delete_laps')}
    <LapLogDelete {api} {t} {language} {onloginchange} ondeleted={() => (round += 1)} />
  {/if}
</section>

<style>
  .filter {
    display: flex;
    flex-wrap: wrap;
    gap: 12px 16px;
  }

  .laps {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .laps > p {
    margin: 0;
  }

  .totals {
    display: flex;
    flex-wrap: wrap;
    gap: 12px 32px;
    margin: 0;
  }

  .totals dt {
    color: var(--muted);
  }

  .totals dd {
    margin: 0;
    font-family: var(--font-numbers);
    font-size: var(--text-xl);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .when {
    white-space: nowrap;
  }

  .plain-list {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .lane-hint {
    margin: 0;
    max-width: 50ch;
  }
</style>
