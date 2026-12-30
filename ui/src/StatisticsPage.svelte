<script lang="ts">
  // The statistics, for everyone: tabs with every driver (and saved team)
  // and every car with their key figures, a comparison of two drivers, and
  // how much went on at the track;
  // each driver, car and team with a page of its own. A filter of period
  // and track profile applies to all of it. The service works the
  // statistics out from the saved results.
  import { shownName } from './lib/driverNames';
  import DataTable from './DataTable.svelte';
  import StatisticsActivity from './StatisticsActivity.svelte';
  import StatisticsCompare from './StatisticsCompare.svelte';
  import StatisticsDetail from './StatisticsDetail.svelte';
  import Tabs from './Tabs.svelte';
  import {
    apiErrorText,
    type Api,
    type Role,
    type Series,
    type StatisticsCarRow,
    type StatisticsDriverRow,
    type StatisticsFigures,
    type StatisticsOverview,
    type StatisticsTeamRow,
  } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import type { Editor } from './lib/menu';
  import { formatSeconds } from './lib/format';
  import {
    noFilter,
    opensHere,
    periods,
    statisticsRange,
    statisticsTabs,
    statisticsUrl,
    type StatisticsFilter,
    type StatisticsSubject,
    type StatisticsTab,
    trackNames,
  } from './lib/statistics';
  import type { Column } from './lib/table';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: string;
    role: Role | null;
    /** A driver's, car's or team's page; `null` for the tabs. */
    editor: Editor | null;
    onopen: (editor: Editor) => void;
    onclose: () => void;
    /** Told the tab shown, for the page's "?" link (lib/help.ts); `null` on a driver's, car's or team's page. */
    ontabshown?: (tab: StatisticsTab | null) => void;
  }

  let { api, t, language, role, editor, onopen, onclose, ontabshown }: Props = $props();

  const fieldId = $props.id();
  let tab = $state<StatisticsTab>('drivers');
  let filter = $state<StatisticsFilter>({ ...noFilter });
  const range = $derived(statisticsRange(filter));

  let overview = $state<StatisticsOverview | null>(null);
  /** The series to filter by; none if they cannot be loaded. */
  let seriesList = $state<Series[]>([]);
  $effect(() => {
    api.seriesList().then(
      (list) => (seriesList = list),
      () => {},
    );
  });
  let loading = $state(true);
  let error = $state<string | null>(null);

  $effect(() => {
    const asked = range;
    loading = true;
    error = null;
    api.statistics(asked).then(
      (reply) => {
        if (asked !== range) return;
        overview = reply;
        loading = false;
      },
      (reason: unknown) => {
        error = apiErrorText(reason, t);
        loading = false;
      },
    );
  });

  /** The driver, car or team whose page is shown, if any. */
  const subject = $derived.by(() => {
    if (editor === null || editor.kind === 'new') return null;
    const kind = editor.kind;
    const id = Number(editor.id);
    if ((kind !== 'driver' && kind !== 'car' && kind !== 'team') || !Number.isInteger(id)) {
      return null;
    }
    return { kind: kind as StatisticsSubject, id };
  });
  $effect(() => ontabshown?.(subject === null ? tab : null));

  function follow(event: MouseEvent, kind: StatisticsSubject, id: number) {
    if (!opensHere(event)) return;
    event.preventDefault();
    onopen({ kind, id: String(id) });
  }

  const names = $derived(trackNames(overview?.tracks ?? []));
  const oneTrack = $derived(filter.track !== '');

  /** The columns of the figures every list shares. */
  function figureColumns<T extends { figures: StatisticsFigures; best_lap_s: number | null }>(
    name: (row: T) => string,
  ): Column<T>[] {
    const figure = (id: keyof StatisticsFigures): Column<T> => ({
      id,
      label: t(`statistics.column.${id as 'races'}`),
      sort: (row) => row.figures[id],
      numeric: true,
    });
    return [
      { id: 'name', label: '', sort: name },
      figure('races'),
      figure('wins'),
      figure('podiums'),
      figure('disqualified'),
      figure('laps'),
      ...(oneTrack
        ? [
            {
              id: 'best',
              label: t('statistics.column.best_lap'),
              sort: (row: T) => row.best_lap_s,
              numeric: true,
            },
          ]
        : []),
    ];
  }

  const withLabel = <T,>(columns: Column<T>[], label: string): Column<T>[] =>
    columns.map((column) => (column.id === 'name' ? { ...column, label } : column));

  const driverColumns = $derived(
    withLabel(
      figureColumns<StatisticsDriverRow>((row) => shownName(row.driver)),
      t('statistics.column.driver'),
    ),
  );
  const carColumns = $derived(
    withLabel(
      figureColumns<StatisticsCarRow>((row) => row.car.name),
      t('statistics.column.car'),
    ),
  );
  const teamColumns = $derived(
    withLabel(
      figureColumns<StatisticsTeamRow>((row) => row.team.name),
      t('statistics.column.team'),
    ),
  );
  const inTeam = (figures: StatisticsFigures, id: string) => {
    const count =
      id === 'races'
        ? figures.races_in_team
        : id === 'wins'
          ? figures.wins_in_team
          : id === 'podiums'
            ? figures.podiums_in_team
            : 0;
    return count > 0 ? t('statistics.in_team', { count }) : undefined;
  };
</script>

{#snippet figureCell(
  figures: StatisticsFigures,
  best: number | null,
  column: { id: string },
  teams: boolean,
)}
  {#if column.id === 'best'}
    <span class="best">{formatSeconds(best)}</span>
  {:else}
    <span title={teams ? inTeam(figures, column.id) : undefined}>
      {figures[column.id as keyof StatisticsFigures]}
    </span>
  {/if}
{/snippet}

<section class="list-page statistics">
  <div class="head">
    <h2>{t('statistics.title')}</h2>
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
        {t('statistics.track')}
        <select id="{fieldId}-track" bind:value={filter.track}>
          <option value="">{t('statistics.all_tracks')}</option>
          {#each overview?.tracks ?? [] as track (track.id)}
            <option value={track.id}>{names.get(track.id)}</option>
          {/each}
        </select>
      </label>
      {#if seriesList.length > 0}
        <label for="{fieldId}-series">
          {t('statistics.series')}
          <select id="{fieldId}-series" bind:value={filter.series}>
            <option value="">{t('statistics.all_series')}</option>
            {#each seriesList as each (each.id)}
              <option value={String(each.id)}>{each.name}</option>
            {/each}
          </select>
        </label>
      {/if}
    </div>
  </div>

  {#if subject !== null}
    <StatisticsDetail
      {api}
      kind={subject.kind}
      id={subject.id}
      {range}
      filterTrack={filter.track}
      tracks={overview?.tracks ?? []}
      {t}
      {language}
      {onopen}
      onback={onclose}
    />
  {:else if error !== null}
    <p class="error" role="alert">{error}</p>
  {:else}
    <Tabs
      tabs={statisticsTabs.map((id) => ({ id, label: t(`statistics.tab.${id}`) }))}
      bind:selected={tab}
      label={t('statistics.tabs')}
      id="statistics"
    >
      {#if tab === 'drivers'}
        <DataTable
          rows={overview?.drivers ?? []}
          columns={driverColumns}
          key={(row) => row.driver.id}
          {t}
          label={t('statistics.tab.drivers')}
          empty={t('statistics.empty')}
          loading={loading && overview === null}
          rowOpen={(row) => onopen({ kind: 'driver', id: String(row.driver.id) })}
        >
          {#snippet cell(row, column)}
            {#if column.id === 'name'}
              <a
                href={statisticsUrl('driver', row.driver.id)}
                onclick={(event) => follow(event, 'driver', row.driver.id)}
              >
                {shownName(row.driver)}
              </a>
            {:else}
              {@render figureCell(row.figures, row.best_lap_s, column, true)}
            {/if}
          {/snippet}
        </DataTable>
        {#if (overview?.teams ?? []).length > 0}
          <h3 class="subhead">{t('statistics.teams')}</h3>
          <DataTable
            rows={overview?.teams ?? []}
            columns={teamColumns}
            key={(row) => row.team.id}
            {t}
            label={t('statistics.teams')}
            empty={t('statistics.empty')}
            rowOpen={(row) => onopen({ kind: 'team', id: String(row.team.id) })}
            search={false}
          >
            {#snippet cell(row, column)}
              {#if column.id === 'name'}
                <a
                  href={statisticsUrl('team', row.team.id)}
                  onclick={(event) => follow(event, 'team', row.team.id)}
                >
                  {row.team.name}
                </a>
              {:else}
                {@render figureCell(row.figures, row.best_lap_s, column, false)}
              {/if}
            {/snippet}
          </DataTable>
        {/if}
      {:else if tab === 'cars'}
        <DataTable
          rows={overview?.cars ?? []}
          columns={carColumns}
          key={(row) => row.car.id}
          {t}
          label={t('statistics.tab.cars')}
          empty={t('statistics.empty')}
          loading={loading && overview === null}
          rowOpen={(row) => onopen({ kind: 'car', id: String(row.car.id) })}
        >
          {#snippet cell(row, column)}
            {#if column.id === 'name'}
              <a
                href={statisticsUrl('car', row.car.id)}
                onclick={(event) => follow(event, 'car', row.car.id)}
              >
                {row.car.name}
              </a>
            {:else}
              {@render figureCell(row.figures, row.best_lap_s, column, false)}
            {/if}
          {/snippet}
        </DataTable>
      {:else if tab === 'activity'}
        <StatisticsActivity
          {api}
          {range}
          allTracks={!oneTrack}
          {t}
          {language}
          {role}
          onfollow={follow}
        />
      {:else}
        <StatisticsCompare
          {api}
          drivers={overview?.drivers ?? []}
          {range}
          filterTrack={filter.track}
          tracks={overview?.tracks ?? []}
          {t}
          {language}
        />
      {/if}
    </Tabs>
  {/if}
</section>

<style>
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    justify-content: space-between;
    gap: 1rem;
  }

  h2 {
    margin: 0;
  }

  .filter {
    display: flex;
    flex-wrap: wrap;
    gap: 12px 16px;
  }

  .best {
    color: var(--fastest);
    font-weight: 600;
  }
</style>
