<script lang="ts">
  // The finish screen of a heat: between the heats of a race in heats it
  // covers every race view, from the end of a heat until the next one is
  // started. Large the heat's result, on the winner screen's podium or in a
  // list; beside it who drives next, always whole, with the tank and tires
  // they start with and where their car goes on within its lap, and below, in the room left, the standings of the
  // round so far. After the last heat the winner screen shows the overall
  // result. Likewise between the groups or drivers of a qualifying by turns,
  // whose standings go by the best lap; after a single driver they stand
  // large in place of a result of one.
  import { lapsWithMetreLap, runMetreLapDigits } from '../lib/metreLaps';
  import LapsCount from '../LapsCount.svelte';
  import type { Snippet } from 'svelte';
  import Trophy from '@lucide/svelte/icons/trophy';
  import FuelBar from '../FuelBar.svelte';
  import TireBar from '../TireBar.svelte';
  import DriverName from './DriverName.svelte';
  import ResultFrame from './ResultFrame.svelte';
  import ResultPodium from './ResultPodium.svelte';
  import { formatLapTime } from '../lib/format';
  import type { MessageKey, Params } from '../lib/i18n';
  import { startText } from '../lib/markEntry';
  import { heatLabel, heatOf, heatsOf, turnsOf } from '../lib/meeting';
  import type { PodiumEntry, Snapshot } from '../lib/protocol';
  import { sessionLabel } from '../lib/session';
  import {
    nextGauges,
    nextSeats,
    ownDrivers,
    qualifyingSoFar,
    roundSoFar,
    rowsShown,
    sideRows,
  } from '../lib/views/heatScreen';
  import { fastestTime } from '../lib/views/standings';
  import { numbersShare } from '../lib/views/resultColumns';
  import { entryViewName, runDrivers } from '../lib/views/names';
  import { entryColor, fastestEntry, gapText, isOwnEntry, podiumLayout } from '../lib/views/podium';

  interface Props {
    snapshot: Snapshot;
    /** The lanes the display chose; `null`: all. Their drivers stand out. */
    lanes: number[] | null;
    vintage?: boolean;
    /** Where the track's logo is served; `null`: none is shown. */
    trackLogo?: string | null;
    /** Whether the display shows its logo. */
    showLogo?: boolean;
    /** What stands at the bottom: race control's buttons. */
    footer?: Snippet;
    t: (key: MessageKey, params?: Params) => string;
  }

  let {
    snapshot,
    lanes,
    vintage = false,
    trackLogo = null,
    showLogo = true,
    footer,
    t,
  }: Props = $props();

  const podium = $derived(snapshot.heat_podium!);
  const plan = $derived(heatsOf(snapshot)!);
  const turns = $derived(turnsOf(snapshot));
  const qualifying = $derived(snapshot.qualifying.plan ?? null);
  const heat = $derived(plan.shown_heat ?? 0);
  const meeting = $derived(qualifying ? null : snapshot.meeting);
  const rounds = $derived(meeting?.rounds ?? []);
  const trackLanes = $derived(snapshot.track.lanes);
  const record = $derived(podium.track_record);

  const drivers = $derived(runDrivers(snapshot));
  const standings = $derived(meeting ? roundSoFar(meeting, heat) : qualifyingSoFar(qualifying!));
  const round = $derived(meeting?.heats[heat]?.round ?? 'heats');
  const alone = $derived(turns === 'drivers');
  /** What stands large. */
  const main = $derived(alone ? standings : podium);
  /** The entry with the fastest lap; that of a qualifying may have come in
   * an earlier group. */
  const fastest = $derived.by(() => {
    const best = fastestEntry(main);
    const overall = qualifying && fastestTime(snapshot.standings, qualifying);
    return overall !== null && best?.best_lap_ms !== overall ? null : best;
  });
  /** The driver just driven, in the standings of all. */
  const justDriven = (entry: PodiumEntry) =>
    alone && entry.driver?.id === plan.heats[heat]?.seats[0]?.driver;
  const next = $derived(nextSeats(plan, drivers));
  const gauges = $derived(nextGauges(next));
  const starting = $derived(next.some((seat) => startText(seat, t) !== null));
  const own = $derived(ownDrivers(plan, heat, lanes));
  const isOwn = (entry: PodiumEntry) => entry.driver !== null && own.includes(entry.driver.id);
  const heights = $derived(sideRows(standings.entries.length, next.length));
  const shown = $derived(rowsShown(standings.entries, heights.rows, own));
  const hidden = $derived(standings.entries.length - shown.size);

  /** How many heats of the round the driver at `index` has driven. */
  const driven = (index: number) => rounds.find((r) => r.round === round)?.standings[index]?.heats;

  /** A list's last column: the first one's time, else the gap. In a
   * qualifying the first has the best lap beside it already. */
  const gap = (entry: PodiumEntry, list: typeof podium) =>
    entry !== list.entries[0]
      ? gapText(entry, list, t)
      : list.ranking === 'qualifying'
        ? ''
        : formatLapTime(entry.time_ms);
  /** The last column of the standings: in a qualifying the best lap. */
  const last = (entry: PodiumEntry) =>
    !qualifying
      ? gap(entry, standings)
      : entry.disqualified
        ? t('winner.disqualified')
        : best(entry);
  const metreDigits = $derived(runMetreLapDigits(snapshot));
  const laps = (entry: PodiumEntry) => lapsWithMetreLap(entry.laps, entry.metre_lap, metreDigits);
  const best = (entry: PodiumEntry) => formatLapTime(entry.best_lap_ms);

  /** The height of a line of the heat's list, in pixels of the draft, and
   * the size of the texts in it. */
  const heatRow = $derived(Math.min(104, (record ? 620 : 704) / main.entries.length));
  const heatSize = $derived(Math.min(0.42 * heatRow, 34));
  /** The size of the lists' numbers, as a share of their texts': on a wide
   * screen, and on one taller than wide. There, where the numbers of the
   * heat's list do not fit beside each other, the best lap stands below the
   * gap (`folded`). */
  const heatNumbers = $derived.by(() => {
    const { entries } = main;
    const pictures = entries.some((entry) => entry.car?.photo) ? 62 : 0;
    const texts = {
      laps: entries.map(laps),
      best: entries.map(best),
      gap: entries.map((entry) => gap(entry, main)),
    };
    const wide = [
      { texts: texts.laps, least: 72 },
      { texts: texts.best, least: 156 },
      { texts: texts.gap, least: 166 },
    ];
    const tall = [
      { texts: texts.laps, least: 52 },
      { texts: texts.best, least: 112 },
      { texts: texts.gap, least: 136 },
    ];
    const room = 370 - pictures;
    const folded = numbersShare(tall, 26, room) < 1;
    return {
      share: numbersShare(wide, heatSize, 510 - 1.5 * pictures),
      folded,
      tall: folded
        ? numbersShare([tall[0], { texts: [...texts.best, ...texts.gap], least: 136 }], 26, room)
        : 1,
    };
  });
  const standingsNumbers = $derived.by(() => {
    const { entries } = standings;
    const columns = (heats: number, lapsLeast: number, gapLeast: number) => [
      ...(qualifying
        ? []
        : [{ texts: entries.map((_, index) => String(driven(index) ?? '')), least: heats }]),
      { texts: entries.map(laps), least: lapsLeast },
      { texts: entries.map(last), least: gapLeast },
    ];
    return {
      share: numbersShare(columns(46, 38, 110), Math.min(0.42 * heights.row, 20), 226),
      tall: numbersShare(columns(60, 50, 150), 26, 386),
    };
  });
</script>

<ResultFrame
  heading={heatOf(plan.heats, heat, t)}
  session={sessionLabel(snapshot, t)}
  badge={t(turns === 'groups' ? 'winner.group_over' : 'winner.heat_over')}
  {vintage}
  {trackLogo}
  {showLogo}
  trackName={snapshot.track.name}
  {footer}
>
  <div class="split">
    <section class="heat">
      {#if podiumLayout(main) === 'podium'}
        <ResultPodium podium={main} {lanes} {trackLanes} {drivers} {metreDigits} {t} />
      {:else}
        <div
          class="rows columns"
          class:folded={heatNumbers.folded}
          style:--row={heatRow}
          style:--wide-share={heatNumbers.share}
          style:--tall-share={heatNumbers.tall}
        >
          <div class="row head">
            <span>{t('winner.position')}</span>
            <span>{t('winner.lane')}</span>
            <span>{t('view.driver')}</span>
            <span class="right">{t('view.laps_short')}</span>
            <span class="right best">{t('view.best_lap')}</span>
            <span class="right gap">
              {t(main.ranking === 'consistency' ? 'winner.total_time' : 'view.gap')}
            </span>
          </div>
          {#each main.entries as entry, index (entry.position)}
            <div
              class="row"
              class:first={index === 0}
              class:own={justDriven(entry) || isOwnEntry(entry, lanes, trackLanes)}
              style:--lane-color={entryColor(entry, trackLanes)}
            >
              <span class="pos">{entry.position}</span>
              <span>
                {#if entry.lane !== null}<span class="chip">{entry.lane + 1}</span>{/if}
              </span>
              <span class="who">
                <span class="name"><DriverName name={entryViewName(entry, drivers, t)} /></span>
                {#if entry.car?.photo}<img class="car-image" src={entry.car.photo} alt="" />{/if}
              </span>
              <span class="mono right number">
                <LapsCount laps={entry.laps} metreLap={entry.metre_lap} digits={metreDigits} {t} />
              </span>
              <span class="mono right number best" class:fastest={entry === fastest}>
                {best(entry)}
              </span>
              <span class="mono right number gap">{gap(entry, main)}</span>
            </div>
          {/each}
        </div>
      {/if}
      {#if record}
        <div class="record">
          <Trophy aria-hidden="true" />{t('winner.track_record_text', {
            time: formatLapTime(record.time_ms),
            previous: formatLapTime(record.previous_ms),
          })}
        </div>
      {/if}
    </section>

    <div class="side">
      {#if next.length > 0}
        <section
          class="rows columns next"
          class:gauged={gauges.length > 0}
          class:stacked={gauges.length > 1}
          class:starting
          style:--row={heights.nextRow}
        >
          <h2>{heatLabel(plan, snapshot.state, t)}</h2>
          {#each next as seat (seat.lane)}
            <div
              class="row"
              class:own={own.includes(seat.driver)}
              style:--lane-color={trackLanes[seat.lane]?.color}
            >
              <span class="chip">{seat.lane + 1}</span>
              <span class="name"><DriverName name={seat.name} /></span>
              {#if starting}<span class="start">{startText(seat, t)}</span>{/if}
              {#if gauges.length > 0}
                <span class="gauges">
                  {#if seat.fuel}<FuelBar fuel={seat.fuel} {t} label />{/if}
                  {#if seat.tires}
                    <TireBar tires={seat.tires} rules={snapshot.tires} {t} label />
                  {/if}
                </span>
              {/if}
            </div>
          {/each}
        </section>
      {/if}

      {#if !alone}
        <section
          class="rows columns standings"
          class:qualifying={qualifying !== null}
          style:--row={heights.row}
          style:--wide-share={standingsNumbers.share}
          style:--tall-share={standingsNumbers.tall}
        >
          <h2>
            {t('meeting.standings')}
            {#if rounds.length > 1}· {t(`meeting.round.${round}`)}{/if}
          </h2>
          <div class="row head">
            <span>{t('winner.position')}</span>
            <span>{t('view.driver')}</span>
            {#if !qualifying}<span class="right">{t('meeting.heats_driven')}</span>{/if}
            <span class="right">{t('view.laps_short')}</span>
            <span class="right">
              {t(
                qualifying
                  ? 'view.best_lap'
                  : standings.ranking === 'consistency'
                    ? 'winner.total_time'
                    : 'view.gap',
              )}
            </span>
          </div>
          {#each standings.entries as entry, index (entry.position)}
            <div
              class="row"
              class:first={index === 0}
              class:own={isOwn(entry)}
              class:left-out={!shown.has(entry)}
              style:--lane-color="var(--accent)"
            >
              <span class="pos">{entry.position}</span>
              <span class="name"><DriverName name={entryViewName(entry, drivers, t)} /></span>
              {#if !qualifying}<span class="mono right number">{driven(index)}</span>{/if}
              <span class="mono right number">
                <LapsCount laps={entry.laps} metreLap={entry.metre_lap} digits={metreDigits} {t} />
              </span>
              <span class="mono right number">{last(entry)}</span>
            </div>
          {/each}
          {#if hidden > 0}<div class="more">{t('winner.more', { count: hidden })}</div>{/if}
        </section>
      {/if}
    </div>
  </div>
</ResultFrame>

<style>
  .heat {
    flex: 1 1 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: calc(24 * var(--v));
  }

  .side {
    flex: 0 0 calc(540 * var(--v));
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: calc(28 * var(--v));
  }

  /* A list whose rows are --row draft pixels apart (lib/views/heatScreen). */
  .rows {
    --gap: min(10, 0.14 * var(--row));
    --share: var(--wide-share);
    gap: calc(var(--gap) * var(--v)) calc(var(--pad) * var(--v));
  }

  .rows h2 {
    margin: 0;
    font-family: var(--font-headings);
    font-size: calc(26 * var(--v));
    line-height: calc(36 * var(--v));
    font-weight: 800;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .rows .row {
    box-sizing: border-box;
    height: calc((var(--row) - var(--gap)) * var(--v));
    padding: 0 calc(var(--pad) * var(--v));
    gap: calc(var(--pad) * var(--v));
    font-size: calc(min(0.42 * var(--row), var(--largest)) * var(--v));
  }

  .rows .row.head {
    height: auto;
    min-height: 0;
    font-size: calc(14 * var(--v));
  }

  .heat .rows {
    --largest: 34;
    --pad: 14;
    --columns: calc((54 + var(--edge)) * var(--v)) calc(54 * var(--v)) minmax(0, 1fr)
      minmax(calc(72 * var(--share) * var(--v)), max-content)
      minmax(calc(156 * var(--share) * var(--v)), max-content)
      minmax(calc((166 + var(--edge)) * var(--share) * var(--v)), max-content);
  }

  .standings {
    --largest: 20;
    --pad: 11;
    --columns: calc((34 + var(--edge)) * var(--v)) minmax(0, 1fr)
      minmax(calc(46 * var(--share) * var(--v)), max-content)
      minmax(calc(38 * var(--share) * var(--v)), max-content)
      minmax(calc((110 + var(--edge)) * var(--share) * var(--v)), max-content);
  }

  .standings.qualifying {
    --columns: calc((34 + var(--edge)) * var(--v)) minmax(0, 1fr)
      minmax(calc(46 * var(--share) * var(--v)), max-content)
      minmax(calc((110 + var(--edge)) * var(--share) * var(--v)), max-content);
  }

  .next {
    flex: none;
    --largest: 20;
    --pad: 11;
    --columns: calc((34 + var(--edge)) * var(--v)) minmax(0, 1fr);
  }

  /* With the tank and tires each driver starts with, as wide as the longest
     needs with its note ("worn"). */
  .next.gauged {
    --columns: calc((34 + var(--edge)) * var(--v)) minmax(0, 1fr)
      minmax(
        calc((12 * min(0.42 * var(--row), var(--largest)) + var(--edge)) * var(--v)),
        max-content
      );
  }

  /* Where each car starts within its lap: long texts in two lines. */
  .next.starting {
    --start: calc(9 * min(0.36 * var(--row), 18) * var(--v));
    --columns: calc((34 + var(--edge)) * var(--v)) minmax(0, 1fr) fit-content(var(--start));
  }

  .next.starting.gauged {
    --columns: calc((34 + var(--edge)) * var(--v)) minmax(0, 1fr) fit-content(var(--start))
      minmax(
        calc((12 * min(0.42 * var(--row), var(--largest)) + var(--edge)) * var(--v)),
        max-content
      );
  }

  .start {
    font-size: calc(min(0.36 * var(--row), 18) * var(--v));
    font-weight: 700;
    line-height: 1.1;
    text-align: right;
  }

  .gauges {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: calc(2 * var(--v));
    min-width: 0;
    font-size: calc(min(0.42 * var(--row), 18) * var(--v));
    white-space: nowrap;
  }

  /* "Tank" and "Tires" as large as the percent beside them: not as the
     screen's other labels (ResultFrame), which the gauges' widths do not
     reckon with. */
  .gauges :global(.label) {
    font-size: inherit;
    font-weight: inherit;
    text-transform: none;
  }

  /* The tank above the tires, as small as two lines have room for. */
  .next.stacked .gauges {
    font-size: calc(min(0.32 * var(--row), 16) * var(--v));
  }

  .who {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: calc(12 * var(--v));
    min-width: 0;
  }

  .who .car-image {
    flex: none;
    height: 1.7em;
    --car-image-edge: calc(2 * var(--v));
  }

  .name {
    min-width: 0;
    font-weight: 600;
  }

  .who .name {
    flex: 1;
  }

  /* As large as two lines have room for inside the row's border: beside the
     fuel bar too, where long names shrink. */
  .side .name {
    font-size: calc(min(0.42 * var(--row), 25) * var(--v));
  }

  .left-out {
    display: none;
  }

  .more {
    padding: 0 calc(11 * var(--v));
    font-size: calc(17 * var(--v));
    color: var(--muted);
  }

  /* Taller than wide (a phone): the parts stack, with everyone in the
     standings. */
  @media (orientation: portrait) {
    .heat,
    .side {
      flex: none;
    }

    .rows .row {
      height: auto;
      min-height: calc(56 * var(--v));
      font-size: calc(26 * var(--v));
    }

    .heat .rows {
      --columns: calc((40 + var(--edge)) * var(--v)) calc(44 * var(--v)) minmax(0, 1fr)
        minmax(calc(52 * var(--share) * var(--v)), max-content)
        minmax(calc(112 * var(--share) * var(--v)), max-content)
        minmax(calc((136 + var(--edge)) * var(--share) * var(--v)), max-content);
    }

    .rows {
      --share: var(--tall-share);
    }

    /* The best lap below the gap. */
    .heat .rows.folded {
      --columns: calc((40 + var(--edge)) * var(--v)) calc(44 * var(--v)) minmax(0, 1fr)
        minmax(calc(52 * var(--share) * var(--v)), max-content)
        minmax(calc((136 + var(--edge)) * var(--share) * var(--v)), max-content);
    }

    .folded .row {
      padding-block: calc(3 * var(--v));
      row-gap: 0;
    }

    .folded .row > * {
      grid-row: 1 / span 2;
    }

    .folded .row > .best {
      grid-area: 2 / 5;
    }

    .folded .row > .gap {
      grid-area: 1 / 5;
    }

    .folded .number.best {
      font-size: calc(0.85em * var(--share));
    }

    .next.gauged .gauges {
      font-size: calc(20 * var(--v));
    }

    .standings {
      --columns: calc((40 + var(--edge)) * var(--v)) minmax(0, 1fr)
        minmax(calc(60 * var(--share) * var(--v)), max-content)
        minmax(calc(50 * var(--share) * var(--v)), max-content)
        minmax(calc((150 + var(--edge)) * var(--share) * var(--v)), max-content);
    }

    .standings.qualifying {
      --columns: calc((40 + var(--edge)) * var(--v)) minmax(0, 1fr)
        minmax(calc(60 * var(--share) * var(--v)), max-content)
        minmax(calc((150 + var(--edge)) * var(--share) * var(--v)), max-content);
    }

    .side .name {
      font-size: inherit;
    }

    .left-out {
      display: grid;
    }

    .more {
      display: none;
    }
  }
</style>
