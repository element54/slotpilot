<script lang="ts">
  // The development of the best lap of one or more drivers, cars or teams:
  // per race day the best lap as a line, and the best so far as a step
  // line, on a track profile chosen here (at first the filter's) and,
  // optionally, on one lane.
  import StatisticsChart, { type ChartSeries } from './StatisticsChart.svelte';
  import type { ResultProfile, StatisticsLapPoint } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { formatSeconds } from './lib/format';
  import {
    bestPerDay,
    chartTrack,
    lanesOn,
    runningBest,
    tracksOf,
    trackNames,
  } from './lib/statistics';

  let {
    subjects,
    tracks,
    filterTrack,
    t,
    language,
  }: {
    /** Whose laps, each with the colour of its lines. */
    subjects: { id: string; name: string; color: string; laps: StatisticsLapPoint[] }[];
    /** The track profiles' names. */
    tracks: ResultProfile[];
    /** The track profile the filter chose; `''` for every one. */
    filterTrack: string;
    t: (key: MessageKey, params?: Params) => string;
    language: string;
  } = $props();

  const fieldId = $props.id();
  let picked = $state('');
  /** The lane shown, counted from 1; `''` for every lane. */
  let lane = $state('');

  const allLaps = $derived(subjects.flatMap((subject) => subject.laps));
  const available = $derived(tracksOf(allLaps, tracks));
  const names = $derived(trackNames(tracks));
  const track = $derived(chartTrack(picked, filterTrack, available));
  const lanes = $derived(lanesOn(allLaps, track));
  const laneShown = $derived(lane !== '' && lanes.includes(Number(lane)) ? Number(lane) : null);
  const series = $derived<ChartSeries[]>(
    subjects.flatMap((subject) => {
      const days = bestPerDay(subject.laps, track, laneShown);
      const named = (key: MessageKey) =>
        subjects.length > 1 ? `${subject.name} · ${t(key)}` : t(key);
      return days.length === 0
        ? []
        : [
            {
              id: `${subject.id}-day`,
              label: named('statistics.best_of_day'),
              values: days,
              color: subject.color,
            },
            {
              id: `${subject.id}-best`,
              label: named('statistics.best_so_far'),
              values: runningBest(days),
              color: subject.color,
              step: true,
            },
          ];
    }),
  );
</script>

<div class="development">
  {#if available.length > 0}
    <div class="fields choices">
      {#if available.length > 1}
        <label for="{fieldId}-track">
          {t('statistics.track')}
          <select
            id="{fieldId}-track"
            value={track}
            onchange={(e) => (picked = e.currentTarget.value)}
          >
            {#each available as each (each.id)}
              <option value={each.id}>{names.get(each.id) ?? each.name}</option>
            {/each}
          </select>
        </label>
      {/if}
      {#if lanes.length > 1}
        <label for="{fieldId}-lane">
          {t('statistics.lane')}
          <select id="{fieldId}-lane" bind:value={lane}>
            <option value="">{t('statistics.all_lanes')}</option>
            {#each lanes as each (each)}
              <option value={String(each)}>{each}</option>
            {/each}
          </select>
        </label>
      {/if}
    </div>
  {/if}
  {#if series.length > 0}
    <StatisticsChart
      {series}
      format={formatSeconds}
      label={t('statistics.chart', { what: t('statistics.development') })}
      {language}
    />
  {:else}
    <p class="muted">{t('statistics.no_laps')}</p>
  {/if}
</div>

<style>
  .development {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 12px 24px;
  }
</style>
