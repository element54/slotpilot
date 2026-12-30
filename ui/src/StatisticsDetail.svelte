<script lang="ts">
  // The statistics of one driver, car or saved team: the key figures, the
  // best lap on each track profile, the development of the best lap, a
  // driver's consistency over time, and the cars, teams or drivers that
  // went with them. The service works them out from the saved results.
  import { shownName } from './lib/driverNames';
  import HelpTip from './HelpTip.svelte';
  import BestLapDevelopment from './BestLapDevelopment.svelte';
  import StatisticsChart from './StatisticsChart.svelte';
  import StatisticsFigures from './StatisticsFigures.svelte';
  import { analysisUrl } from './lib/analysis';
  import {
    apiErrorText,
    type Api,
    type CarStatistics,
    type DriverStatistics,
    type ResultProfile,
    type StatisticsRange,
    type TeamStatistics,
  } from './lib/api';
  import { formatSeconds, formatSpread, formatWhen } from './lib/format';
  import { recordDriver } from './lib/records';
  import { resultTitle } from './lib/results';
  import type { MessageKey, Params } from './lib/i18n';
  import type { Editor } from './lib/menu';
  import {
    meanSpreadPerDay,
    opensHere,
    statisticsUrl,
    type StatisticsSubject,
    trackNames,
  } from './lib/statistics';
  import EditorPanel from './EditorPanel.svelte';

  let {
    api,
    kind,
    id,
    range,
    filterTrack,
    tracks,
    t,
    language,
    onopen,
    onback,
  }: {
    api: Api;
    kind: StatisticsSubject;
    id: number;
    range: StatisticsRange;
    filterTrack: string;
    tracks: ResultProfile[];
    t: (key: MessageKey, params?: Params) => string;
    language: string;
    onopen: (editor: Editor) => void;
    onback: () => void;
  } = $props();

  const names = $derived(trackNames(tracks));

  /** Opens the statistics of another driver, car or team in the page. */
  function follow(event: MouseEvent, next: StatisticsSubject, nextId: number) {
    if (!opensHere(event)) return;
    event.preventDefault();
    onopen({ kind: next, id: String(nextId) });
  }

  type Loaded =
    | { kind: 'driver'; stats: DriverStatistics }
    | { kind: 'car'; stats: CarStatistics }
    | { kind: 'team'; stats: TeamStatistics };

  let loaded = $state<Loaded | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    const asked = { kind, id, range };
    // Whether the page still asks this: a newer question may come before
    // the answer, or the page be left.
    let current = true;
    error = null;
    const request: Promise<Loaded> =
      asked.kind === 'driver'
        ? api.driverStatistics(asked.id, asked.range).then((stats) => ({ kind: 'driver', stats }))
        : asked.kind === 'car'
          ? api.carStatistics(asked.id, asked.range).then((stats) => ({ kind: 'car', stats }))
          : api.teamStatistics(asked.id, asked.range).then((stats) => ({ kind: 'team', stats }));
    request.then(
      (reply) => {
        if (current) loaded = reply;
      },
      (reason: unknown) => {
        if (current) error = apiErrorText(reason, t);
      },
    );
    return () => {
      current = false;
    };
  });

  const shown = $derived(loaded?.kind === kind ? loaded : null);
  const name = $derived(
    shown === null
      ? ''
      : shown.kind === 'driver'
        ? shownName(shown.stats.driver)
        : shown.kind === 'car'
          ? shown.stats.car.name
          : shown.stats.team.name,
  );
  const spreads = $derived(shown?.kind === 'driver' ? shown.stats.consistency : []);
  const spreadDays = $derived(meanSpreadPerDay(spreads, filterTrack));
  const meanSpread = $derived(
    spreads.length === 0
      ? null
      : spreads.reduce((sum, point) => sum + point.spread_s, 0) / spreads.length,
  );
  /** Who drove with a car or a team. */
  const drivers = $derived(shown === null || shown.kind === 'driver' ? [] : shown.stats.drivers);
</script>

<EditorPanel {t} title={name} backLabel={t('statistics.back')} {onback} panel={false}>
  {#snippet head()}
    <span class="muted">{t(`statistics.kind.${kind}`)}</span>
  {/snippet}

  {#if error !== null}
    <p class="error" role="alert">{error}</p>
  {:else if shown === null}
    <p class="muted" role="status">{t('state.loading')}</p>
  {:else}
    <StatisticsFigures figures={shown.stats.figures} teams={shown.kind === 'driver'} {t} />

    <h3 class="subhead">{t('statistics.best_laps')}</h3>
    {#if shown.stats.best_laps.length === 0}
      <p class="muted">{t('statistics.no_best_laps')}</p>
    {:else}
      <div class="table-frame fit">
        <table>
          <thead>
            <tr>
              <th>{t('statistics.column.track')}</th>
              <th class="num">{t('statistics.column.best_lap')}</th>
              <th class="num">{t('statistics.column.lane')}</th>
              <th>
                {t(kind === 'driver' ? 'statistics.column.car' : 'statistics.column.driver')}
              </th>
              <th>{t('statistics.column.run')}</th>
            </tr>
          </thead>
          <tbody>
            {#each shown.stats.best_laps as lap (lap.track.id)}
              <tr>
                <td>{names.get(lap.track.id) ?? lap.track.name}</td>
                <td class="num best">{formatSeconds(lap.time_s)}</td>
                <td class="num">{lap.lane ?? '–'}</td>
                <td>
                  {(kind === 'driver' ? lap.car?.name : recordDriver(lap, t)) ?? ''}
                </td>
                <td>
                  <a class="title" href={analysisUrl(lap.result)}>
                    {resultTitle(lap, t, lap.name)}
                  </a>
                  <span class="muted">{formatWhen(lap.started_at, language)}</span>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}

    <h3 class="subhead">{t('statistics.development')}</h3>
    <BestLapDevelopment
      subjects={[{ id: 'one', name, color: 'var(--accent)', laps: shown.stats.laps }]}
      {tracks}
      {filterTrack}
      {t}
      {language}
    />

    {#if shown.kind === 'driver'}
      <h3 class="subhead">
        {t('statistics.consistency')}<HelpTip {t} text={t('statistics.consistency_hint')} />
      </h3>
      {#if spreadDays.length === 0}
        <p class="muted">{t('statistics.no_consistency')}</p>
      {:else}
        <p>
          {t('statistics.rated_runs', { count: spreads.length, spread: formatSpread(meanSpread) })}
        </p>
        <StatisticsChart
          series={[
            {
              id: 'spread',
              label: t('statistics.spread_of_day'),
              values: spreadDays,
              color: 'var(--personal-best)',
            },
          ]}
          format={(value) => formatSpread(value)}
          label={t('statistics.chart', { what: t('statistics.consistency') })}
          {language}
        />
      {/if}

      {#if shown.stats.cars.length > 0}
        <h3 class="subhead">{t('statistics.cars_driven')}</h3>
        <div class="table-frame fit">
          <table>
            <thead>
              <tr>
                <th>{t('statistics.column.car')}</th>
                <th class="num">{t('statistics.column.races')}</th>
                <th class="num">{t('statistics.column.laps')}</th>
              </tr>
            </thead>
            <tbody>
              {#each shown.stats.cars as used (used.car.id)}
                <tr>
                  <td>
                    <a
                      href={statisticsUrl('car', used.car.id)}
                      onclick={(event) => follow(event, 'car', used.car.id)}
                    >
                      {used.car.name}
                    </a>
                  </td>
                  <td class="num">{used.races}</td>
                  <td class="num">{used.laps}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}

      {#if shown.stats.teams.length > 0}
        <h3 class="subhead">{t('statistics.teams_driven')}</h3>
        <div class="table-frame fit">
          <table>
            <thead>
              <tr>
                <th>{t('statistics.column.team')}</th>
                <th class="num">{t('statistics.column.races')}</th>
                <th class="num">{t('statistics.column.laps')}</th>
              </tr>
            </thead>
            <tbody>
              {#each shown.stats.teams as used (used.team.id)}
                <tr>
                  <td>
                    <a
                      href={statisticsUrl('team', used.team.id)}
                      onclick={(event) => follow(event, 'team', used.team.id)}
                    >
                      {used.team.name}
                    </a>
                  </td>
                  <td class="num">{used.races}</td>
                  <td class="num">{used.laps}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    {:else if drivers.length > 0}
      <h3 class="subhead">
        {t(kind === 'car' ? 'statistics.driven_by' : 'statistics.members')}
      </h3>
      <div class="table-frame fit">
        <table>
          <thead>
            <tr>
              <th>{t('statistics.column.driver')}</th>
              <th class="num">{t('statistics.column.races')}</th>
              <th class="num">{t('statistics.column.laps')}</th>
            </tr>
          </thead>
          <tbody>
            {#each drivers as used (used.driver.id)}
              <tr>
                <td>
                  <a
                    href={statisticsUrl('driver', used.driver.id)}
                    onclick={(event) => follow(event, 'driver', used.driver.id)}
                  >
                    {shownName(used.driver)}
                  </a>
                </td>
                <td class="num">{used.races}</td>
                <td class="num">{used.laps}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  {/if}
</EditorPanel>

<style>
  .best {
    color: var(--fastest);
    font-weight: 600;
  }
</style>
