<script lang="ts">
  // The laps of the track by month or year, a bar each, of races, practice
  // and free driving on top of each other; the same as a table below it.
  // Logic in lib/activity.ts.
  import ChartFrame from './ChartFrame.svelte';
  import {
    barAxis,
    barLabels,
    chartKinds,
    lapKindColors,
    lapsOf,
    pointLabel,
    pointName,
    pointText,
  } from './lib/activity';
  import type { Activity } from './lib/api';
  import { formatNumber } from './lib/format';
  import type { Translate } from './lib/i18n';

  let { course, t, language }: { course: Activity['course']; t: Translate; language: string } =
    $props();

  /** The room a month below its bar takes, and a year. */
  const LABEL_ROOM = { month: 76, year: 44 };

  const points = $derived(course.points);
  const kinds = $derived(chartKinds(points));
  const axis = $derived(barAxis(points));
  const most = $derived(axis[0]);
  const title = $derived(t(`statistics.activity.course.${course.unit}`));
  const number = (value: number) => formatNumber(value, language);

  let width = $state(0);
  const labels = $derived(
    barLabels(points.length, width, LABEL_ROOM[course.unit]).map(({ index, at, align }) => ({
      text: pointLabel(points[index].period, language),
      at,
      align,
    })),
  );
</script>

<ChartFrame
  values={axis.map((laps) => ({ text: number(laps), at: 1 - laps / most }))}
  {labels}
  keys={kinds.map(({ kind, laps }) => ({
    id: kind,
    label: `${t(`statistics.activity.kind.${kind}`)}: ${number(laps)}`,
    color: lapKindColors[kind],
  }))}
  bind:width
>
  <div class="bars" role="img" aria-label={t('statistics.chart', { what: title })}>
    {#each points as point (point.period)}
      <div class="place" title={pointText(point, language, t)}>
        <div class="bar" style:height="{(lapsOf(point) / most) * 100}%">
          {#each kinds.toReversed() as { kind } (kind)}
            {#if point[kind] > 0}
              <div style:flex-grow={point[kind]} style:background={lapKindColors[kind]}></div>
            {/if}
          {/each}
        </div>
      </div>
    {/each}
  </div>
  {#snippet mark(key)}
    <span class="swatch" style:background={key.color}></span>
  {/snippet}
</ChartFrame>

<details class="fold">
  <summary>{t('statistics.activity.as_table')}</summary>
  <div class="table-frame compact fit">
    <table aria-label={title}>
      <thead>
        <tr>
          <th>{t(`statistics.activity.unit.${course.unit}`)}</th>
          {#each kinds as { kind } (kind)}
            <th class="num">{t(`statistics.activity.kind.${kind}`)}</th>
          {/each}
          <th class="num">{t('statistics.activity.total')}</th>
        </tr>
      </thead>
      <tbody>
        {#each points as point (point.period)}
          <tr>
            <td class="period">{pointName(point.period, language)}</td>
            {#each kinds as { kind } (kind)}
              <td class="num">{number(point[kind])}</td>
            {/each}
            <td class="num">{number(lapsOf(point))}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</details>

<style>
  .bars {
    display: flex;
    height: 100%;
  }

  /* The whole height above a month tells its laps, not only the bar. */
  .place {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    justify-content: end;
    align-items: center;
    padding-inline: 1px;
  }

  .place:hover {
    background: color-mix(in srgb, var(--muted) 12%, transparent);
  }

  .bar {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
    max-width: 32px;
    overflow: hidden;
    border-radius: 4px 4px 0 0;
  }

  /* The colours tell the kinds apart, so they stay on paper and with the
     system's forced colours. */
  .bar > div,
  .swatch {
    print-color-adjust: exact;
    forced-color-adjust: none;
  }

  .bar > div {
    flex-basis: 0;
    min-height: 1px;
  }

  .period {
    white-space: nowrap;
  }

  .swatch {
    width: 14px;
    height: 14px;
    border-radius: 4px;
  }
</style>
