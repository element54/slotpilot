<script lang="ts">
  // Two drivers side by side: their duel record from the races they both
  // drove, their key figures and best lap on each track profile, and both
  // developments of the best lap in one chart.
  import { withPickNames } from './lib/driverNames';
  import BestLapDevelopment from './BestLapDevelopment.svelte';
  import PickBox from './PickBox.svelte';
  import {
    apiErrorText,
    type Api,
    type DriverStatistics,
    type Duel,
    type ResultProfile,
    type StatisticsDriverRow,
    type StatisticsRange,
  } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { idEntries } from './lib/pick';
  import { formatSeconds } from './lib/format';
  import { compared, fasterLap, leader, trackNames } from './lib/statistics';

  let {
    api,
    drivers,
    range,
    filterTrack,
    tracks,
    t,
    language,
  }: {
    api: Api;
    /** The drivers to pick from. */
    drivers: StatisticsDriverRow[];
    range: StatisticsRange;
    filterTrack: string;
    tracks: ResultProfile[];
    t: (key: MessageKey, params?: Params) => string;
    language: string;
  } = $props();

  const fieldId = $props.id();
  let first = $state('');
  let second = $state('');
  let both = $state<{
    key: string;
    stats: [DriverStatistics, DriverStatistics];
    duel: Duel;
  } | null>(null);
  let error = $state<string | null>(null);

  const entries = $derived(idEntries(withPickNames(drivers.map((row) => row.driver))));
  const asked = $derived(first !== '' && second !== '' && first !== second);
  const key = $derived(`${first}:${second}`);

  $effect(() => {
    if (!asked) return;
    const [a, b, wanted, within] = [Number(first), Number(second), key, range];
    error = null;
    Promise.all([
      api.driverStatistics(a, within),
      api.driverStatistics(b, within),
      api.duel(a, b, within),
    ]).then(
      ([statsA, statsB, duel]) => {
        if (wanted === key && within === range) both = { key, stats: [statsA, statsB], duel };
      },
      (reason: unknown) => {
        error = apiErrorText(reason, t);
      },
    );
  });

  const shown = $derived(asked && both?.key === key ? both : null);
  const COLORS = ['var(--accent)', 'var(--highlight)'];
  const names = $derived(trackNames(tracks));
  /** Every track either drove on, by name, with each one's best lap. */
  const bestLaps = $derived.by(() => {
    if (shown === null) return [];
    const ids = new Map<string, ResultProfile>();
    for (const stats of shown.stats) {
      for (const lap of stats.best_laps) ids.set(lap.track.id, lap.track);
    }
    return [...ids.values()]
      .sort((a, b) => a.name.localeCompare(b.name))
      .map((track) => ({
        track,
        times: shown.stats.map(
          (stats) => stats.best_laps.find((lap) => lap.track.id === track.id)?.time_s ?? null,
        ),
      }));
  });
</script>

<section class="compare">
  <div class="fields pickers">
    <div class="combo-labelled">
      <label for="{fieldId}-first">{t('statistics.compare.first')}</label>
      <PickBox
        id="{fieldId}-first"
        bind:value={first}
        {entries}
        label={t('statistics.compare.first')}
        placeholder={t('statistics.compare.first')}
        {t}
      />
    </div>
    <div class="combo-labelled">
      <label for="{fieldId}-second">{t('statistics.compare.second')}</label>
      <PickBox
        id="{fieldId}-second"
        bind:value={second}
        {entries}
        label={t('statistics.compare.second')}
        placeholder={t('statistics.compare.second')}
        {t}
      />
    </div>
  </div>

  {#if !asked}
    <p class="muted">{t('statistics.compare.pick')}</p>
  {:else if error !== null}
    <p class="error" role="alert">{error}</p>
  {:else if shown === null}
    <p class="muted" role="status">{t('state.loading')}</p>
  {:else}
    {@const [a, b] = shown.stats}
    {@const [one, other] = withPickNames([a.driver, b.driver])}
    <div class="duel" aria-label={t('statistics.compare.duel')}>
      <span class="name" style:color={COLORS[0]}>{one.name}</span>
      <strong class="score mono">{shown.duel.first_ahead} : {shown.duel.second_ahead}</strong>
      <span class="name" style:color={COLORS[1]}>{other.name}</span>
      <span class="muted races">
        {shown.duel.races === 0
          ? t('statistics.compare.no_duel')
          : `${t('statistics.compare.duel')} ${t('statistics.compare.duel_races', { count: shown.duel.races })}`}
      </span>
    </div>

    <div class="table-frame fit">
      <table>
        <thead>
          <tr>
            <th>{t('statistics.compare.figure')}</th>
            <th class="num">{one.name}</th>
            <th class="num">{other.name}</th>
          </tr>
        </thead>
        <tbody>
          {#each compared as figure (figure)}
            {@const ahead = leader(figure, a.figures, b.figures)}
            <tr>
              <th scope="row">{t(`statistics.column.${figure}`)}</th>
              <td class="num" class:ahead={ahead === 0}>{a.figures[figure]}</td>
              <td class="num" class:ahead={ahead === 1}>{b.figures[figure]}</td>
            </tr>
          {/each}
          {#each bestLaps as row (row.track.id)}
            {@const faster = fasterLap(row.times[0], row.times[1])}
            <tr>
              <th scope="row">
                {t('statistics.column.best_lap')} · {names.get(row.track.id) ?? row.track.name}
              </th>
              <td class="num" class:ahead={faster === 0}>{formatSeconds(row.times[0])}</td>
              <td class="num" class:ahead={faster === 1}>{formatSeconds(row.times[1])}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <h3 class="subhead">{t('statistics.development')}</h3>
    <BestLapDevelopment
      subjects={[
        { id: 'first', name: one.name, color: COLORS[0], laps: a.laps },
        { id: 'second', name: other.name, color: COLORS[1], laps: b.laps },
      ]}
      {tracks}
      {filterTrack}
      {t}
      {language}
    />
  {/if}
</section>

<style>
  .compare {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .pickers {
    display: flex;
    flex-wrap: wrap;
    gap: 12px 24px;
  }

  .pickers .combo-labelled {
    min-width: 240px;
  }

  .duel {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 16px;
    padding: 12px 16px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface);
  }

  .duel .name {
    font-size: var(--text-xl);
    font-weight: 700;
  }

  .duel .score {
    font-size: 2em;
  }

  .duel .races {
    flex-basis: 100%;
  }

  tbody th {
    color: inherit;
    font-weight: 400;
  }

  /* The better of the two. */
  td.ahead {
    font-weight: 700;
    text-decoration: underline;
    text-decoration-thickness: 2px;
    text-underline-offset: 4px;
  }
</style>
