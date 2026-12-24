<script lang="ts">
  // How much went on at the track, for everyone: the totals beside those of
  // the period before, the laps by month or year, who drove most and won
  // most in a row, and the most the track has seen. The service counts it
  // all; the logic is in lib/activity.ts.
  import ActivityChart from './ActivityChart.svelte';
  import HelpTip from './HelpTip.svelte';
  import {
    activityTiles,
    chartKinds,
    driven,
    gapText,
    lengthsMissing,
    nothingDriven,
    starterName,
    streakRuns,
  } from './lib/activity';
  import {
    apiErrorText,
    type Activity,
    type ActivityRace,
    type Api,
    type Role,
    type StatisticsRange,
  } from './lib/api';
  import { shownName } from './lib/driverNames';
  import { formatDate, formatDays, formatNumber } from './lib/format';
  import { localNumber, type Translate } from './lib/i18n';
  import { pageUrl } from './lib/menu';
  import { can } from './lib/permissions';
  import { resultTitle } from './lib/results';
  import { localDay, statisticsUrl, trackName, type StatisticsSubject } from './lib/statistics';
  import Equal from '@lucide/svelte/icons/equal';
  import TrendingDown from '@lucide/svelte/icons/trending-down';
  import TrendingUp from '@lucide/svelte/icons/trending-up';

  interface Props {
    api: Api;
    range: StatisticsRange;
    /** Laps of every track are counted, so races name theirs. */
    allTracks: boolean;
    t: Translate;
    language: string;
    role: Role | null;
    /** A click on a link to a driver's page. */
    onfollow: (event: MouseEvent, kind: StatisticsSubject, id: number) => void;
  }

  let { api, range, allTracks, t, language, role, onfollow }: Props = $props();

  const id = $props.id();
  let activity = $state.raw<Activity | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    const asked = range;
    error = null;
    api.activity(asked).then(
      (reply) => {
        if (asked === range) activity = reply;
      },
      (reason: unknown) => {
        if (asked === range) error = apiErrorText(reason, t);
      },
    );
  });

  const number = (value: number) => formatNumber(value, language);
  const icons = { more: TrendingUp, less: TrendingDown, same: Equal };
  const today = localDay(new Date().toISOString());
</script>

{#snippet driver(who: { id: number; name: string; birth_year?: number })}
  <a href={statisticsUrl('driver', who.id)} onclick={(event) => onfollow(event, 'driver', who.id)}>
    {shownName(who)}
  </a>
{/snippet}

{#snippet raceLink(race: ActivityRace)}
  <dd class="detail">
    <a class="title" href={pageUrl('results', { kind: 'view', id: String(race.result) })}>
      {resultTitle({ ...race, heat: null }, t, race.name)}
    </a>
  </dd>
  <dd class="detail muted">
    {formatDate(race.started_at, language)}{#if allTracks}{` · ${trackName(race.track, t)}`}{/if}
  </dd>
{/snippet}

{#snippet heading(name: string, text: string, hint?: string)}
  <h3 class="subhead" id="{id}-{name}">
    {text}{#if hint}<HelpTip {t} topic={text} text={hint} />{/if}
  </h3>
{/snippet}

{#if error !== null}
  <p class="error" role="alert">{error}</p>
{:else if activity === null}
  <p class="muted" role="status">{t('state.loading')}</p>
{:else if nothingDriven(activity)}
  <p class="muted">{t('statistics.activity.empty')}</p>
{:else}
  {@const { totals, days, before, busiest_day, most_starters, closest_finish } = activity}
  {@const laps = activity.most_laps}
  {@const raceDays = activity.most_race_days}
  {@const streaks = activity.winning_streaks}
  {@const ways = laps.some((row) => row.distance.mm !== null)}
  <div class="activity">
    {#if before?.days.first && before.days.last && days.first && days.last}
      <p class="muted">
        {t('statistics.activity.compared', {
          days: formatDays(days.first, days.last, language),
          before: formatDays(before.days.first, before.days.last, language),
        })}
      </p>
    {/if}
    <dl class="figures">
      {#each activityTiles(activity, language, t) as tile (tile.id)}
        <div>
          <dt>{tile.label}<HelpTip {t} topic={tile.label} text={tile.hint} /></dt>
          <dd class="mono">{tile.value}</dd>
          {#if tile.change}
            {#if tile.change.trend}
              {@const Icon = icons[tile.change.trend]}
              <dd class="detail"><Icon aria-hidden="true" /> {tile.change.text}</dd>
            {/if}
            <dd class="detail muted">
              {t('statistics.activity.before', { amount: tile.change.before })}
            </dd>
          {/if}
        </div>
      {/each}
    </dl>
    {#if lengthsMissing(totals.distance)}
      {#if can(role, 'edit_track_profiles')}
        <p class="hint">
          {t('statistics.activity.no_lengths')}
          <a href={pageUrl('track_profiles')}>{t('statistics.activity.to_tracks')}</a>
        </p>
      {/if}
    {:else if totals.distance.laps_without > 0}
      <p class="hint">
        {t('lap_log.without_length', { count: localNumber(totals.distance.laps_without) })}
      </p>
    {/if}

    {#if chartKinds(activity.course.points).length > 0}
      {@render heading('course', t(`statistics.activity.course.${activity.course.unit}`))}
      <ActivityChart course={activity.course} {t} {language} />
    {/if}

    {#if laps.length + raceDays.length + streaks.length > 0}
      <div class="lists">
        {#if laps.length > 0}
          <section>
            {@render heading(
              'laps',
              t('statistics.activity.most_laps'),
              t('statistics.activity.most_laps_hint'),
            )}
            <div class="table-frame">
              <table aria-labelledby="{id}-laps">
                <thead>
                  <tr>
                    <th class="num">{t('statistics.activity.place')}</th>
                    <th>{t('statistics.column.driver')}</th>
                    <th class="num">{t('statistics.column.laps')}</th>
                    {#if ways}<th class="num">{t('statistics.activity.distance')}</th>{/if}
                  </tr>
                </thead>
                <tbody>
                  {#each laps as row (row.driver.id)}
                    <tr>
                      <td class="num">{row.place}</td>
                      <td>{@render driver(row.driver)}</td>
                      <td class="num">{number(row.laps)}</td>
                      {#if ways}
                        <td class="num way">{driven(row.distance, language, t)}</td>
                      {/if}
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          </section>
        {/if}
        {#if raceDays.length > 0}
          <section>
            {@render heading('race-days', t('statistics.activity.most_race_days'))}
            <div class="table-frame">
              <table aria-labelledby="{id}-race-days">
                <thead>
                  <tr>
                    <th class="num">{t('statistics.activity.place')}</th>
                    <th>{t('statistics.column.driver')}</th>
                    <th class="num">{t('statistics.activity.race_days')}</th>
                    <th class="num">{t('statistics.column.races')}</th>
                  </tr>
                </thead>
                <tbody>
                  {#each raceDays as row (row.driver.id)}
                    <tr>
                      <td class="num">{row.place}</td>
                      <td>{@render driver(row.driver)}</td>
                      <td class="num">{number(row.race_days)}</td>
                      <td class="num">{number(row.races)}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          </section>
        {/if}
        {#if streaks.length > 0}
          <section>
            {@render heading(
              'streaks',
              t('statistics.activity.streaks'),
              t('statistics.activity.streaks_hint'),
            )}
            <div class="table-frame">
              <table aria-labelledby="{id}-streaks">
                <thead>
                  <tr>
                    <th class="num">{t('statistics.activity.place')}</th>
                    <th>{t('statistics.column.driver')}</th>
                    <th class="num">{t('statistics.column.wins')}</th>
                    <th>{t('statistics.activity.days')}</th>
                  </tr>
                </thead>
                <tbody>
                  {#each streaks as { place, driver: who, streak } (who.id)}
                    <tr>
                      <td class="num">{place}</td>
                      <td>
                        {@render driver(who)}
                        {#if streak.wins_in_team > 0}
                          <span class="cell-detail">
                            {t('statistics.in_team', { count: streak.wins_in_team })}
                          </span>
                        {/if}
                      </td>
                      <td class="num">{number(streak.wins)}</td>
                      <td>
                        {formatDays(streak.first, streak.last, language)}
                        {#if streakRuns(streak, activity, today)}
                          <span class="tag">{t('statistics.activity.running')}</span>
                        {/if}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          </section>
        {/if}
      </div>
    {/if}

    {#if busiest_day || most_starters || closest_finish}
      {@render heading('maxima', t('statistics.activity.maxima'))}
      <dl class="figures wide" aria-labelledby="{id}-maxima">
        {#if busiest_day}
          <div>
            <dt>{t('statistics.activity.busiest_day')}</dt>
            <dd>
              {t('statistics.activity.lap_count', { count: localNumber(busiest_day.laps) })}
            </dd>
            <dd class="detail">{formatDate(busiest_day.day, language, 'long')}</dd>
          </div>
        {/if}
        {#if most_starters}
          <div>
            <dt>{t('statistics.activity.most_starters')}</dt>
            <dd>{t('statistics.activity.starters', { count: most_starters.starters })}</dd>
            {@render raceLink(most_starters.race)}
          </div>
        {/if}
        {#if closest_finish}
          {@const hint = t('statistics.activity.closest_finish_hint')}
          {@const label = t('statistics.activity.closest_finish')}
          <div>
            <dt>{label}<HelpTip {t} topic={label} text={hint} /></dt>
            <dd>{gapText(closest_finish.gap_s)}</dd>
            <dd class="detail">
              {t('statistics.activity.first_before', {
                first: starterName(closest_finish.first, t),
                second: starterName(closest_finish.second, t),
                count: localNumber(closest_finish.laps),
              })}
            </dd>
            {@render raceLink(closest_finish.race)}
          </div>
        {/if}
      </dl>
    {/if}
  </div>
{/if}

<style>
  .activity {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .activity > p {
    margin: 0;
  }

  .lists {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 400px), 1fr));
    align-items: start;
    gap: 12px 24px;
  }

  .lists section {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  /* The place, as narrow as its heading. */
  .lists th:first-child {
    width: 1%;
  }

  /* "About" goes above the number on a phone. */
  .lists td.way {
    white-space: normal;
  }
</style>
