<script lang="ts">
  // The winner screen: once a race, a mini race, a qualifying or a race in
  // heats is over, it covers every race view until race control goes back
  // to setup. Up to three drivers stand on a podium (second, first, third);
  // with more, the winner gets a large card beside the list of all. The
  // finish screen of a heat (HeatScreen) looks the same.
  import { shownName } from '../lib/driverNames';
  import { lapsWithMetreLap, runMetreLapDigits } from '../lib/metreLaps';
  import LapsCount from '../LapsCount.svelte';
  import type { Snippet } from 'svelte';
  import Trophy from '@lucide/svelte/icons/trophy';
  import Confetti from './Confetti.svelte';
  import DriverName from './DriverName.svelte';
  import ResultFrame from './ResultFrame.svelte';
  import ResultPodium from './ResultPodium.svelte';
  import { formatLapTime } from '../lib/format';
  import type { MessageKey, Params } from '../lib/i18n';
  import { laneNumber } from '../lib/lanes';
  import type { PodiumEntry, Snapshot } from '../lib/protocol';
  import { nextSectionText, openEvening } from '../lib/evening';
  import { eveningName } from '../lib/raceDay';
  import { sessionTitle } from '../lib/session';
  import { clockText, raceClock } from '../lib/views/clock';
  import { entryViewName, runDrivers } from '../lib/views/names';
  import {
    averageLapMs,
    entryColor,
    entryName,
    fastestEntry,
    gapText,
    isOwnEntry,
    ownCompetitors,
    podiumLayout,
    recordName,
  } from '../lib/views/podium';
  import { numbersShare, numberWidth } from '../lib/views/resultColumns';
  import { cardNeeds, listNeeds } from '../lib/views/winnerCard';
  import { winnerRows } from '../lib/series';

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

  /** The rows of a series' table the screen shows at most. */
  const SERIES_ROWS = 5;

  const podium = $derived(snapshot.podium!);
  const qualifying = $derived(podium.ranking === 'qualifying');
  const layout = $derived(podiumLayout(podium));
  const winner = $derived(podium.entries[0]);
  const fastest = $derived(fastestEntry(podium));
  const record = $derived(podium.track_record);
  const title = $derived(qualifying ? t('winner.pole') : t('winner.title'));

  const drivers = $derived(runDrivers(snapshot));
  /** On one line. */
  const name = (entry: PodiumEntry) => entryName(entry, t);
  const color = (entry: PodiumEntry) => entryColor(entry, snapshot.track.lanes);
  const own = (entry: PodiumEntry) => isOwnEntry(entry, lanes, snapshot.track.lanes);
  const isFastest = (entry: PodiumEntry) => !qualifying && fastest === entry;

  const metreDigits = $derived(runMetreLapDigits(snapshot));
  const laps = (entry: PodiumEntry) => lapsWithMetreLap(entry.laps, entry.metre_lap, metreDigits);

  /** The list's last column: the winner's time, else the gap. */
  function listGap(entry: PodiumEntry): string {
    if (entry !== winner) return gapText(entry, podium, t);
    return formatLapTime(qualifying ? entry.best_lap_ms : entry.time_ms);
  }

  /** The size of the list's numbers, as a share of its text's: beside each
   * other on a wide screen, and on one taller than wide. */
  const pictured = $derived(podium.entries.some((entry) => entry.car?.photo));
  const k = $derived(Math.min(1, 8 / podium.entries.length));
  const columns = $derived([
    {
      texts: podium.entries.map(laps),
      least: 60,
    },
    { texts: podium.entries.map(listGap), least: 120 },
  ]);
  /** Whether the list takes the room it has with the cars' images. */
  const wide = $derived(pictured || numbersShare(columns, 22 * k, 202) < 1);
  const share = $derived(numbersShare(columns, 22 * k, pictured ? 222 : 282));
  const tallShare = $derived(numbersShare(columns, 26, pictured ? 302 : 362));

  /** The winner's numbers in their tiles; the margin, which may be in words,
   * takes two tiles where one is too narrow. */
  const VALUE = 40;
  const tileRoom = $derived(wide ? 194 : 218);
  const margin = $derived(podium.entries.length > 1 ? gapText(podium.entries[1], podium, t) : '');
  const values = $derived([
    formatLapTime(qualifying ? winner.best_lap_ms : winner.time_ms),
    laps(winner),
    formatLapTime(winner.best_lap_ms),
  ]);
  const longMargin = $derived(numberWidth(margin, VALUE) > tileRoom);
  const tileShare = $derived(
    Math.min(...values.map((text) => numbersShare([{ texts: [text], least: 0 }], VALUE, tileRoom))),
  );
  /** On a screen taller than wide: two tiles beside each other, not three. */
  const twoTiles = $derived([margin, ...values].some((text) => numberWidth(text, VALUE) > 158));

  /** The race day the run is of; a mini race is of none. */
  const evening = $derived(snapshot.kind === 'mini' ? null : openEvening(snapshot));

  /** The series the race counts for, with its table after it. */
  const series = $derived(podium.series ?? null);
  /** The competitors of the display's lanes among its rows. */
  const ownSeries = $derived(
    series === null ? [] : ownCompetitors(lanes, snapshot.track.lanes, series.kind),
  );
  const seriesRows = $derived(
    series === null ? [] : winnerRows(series.rows, SERIES_ROWS, ownSeries),
  );
  const seriesTitle = $derived(
    series === null
      ? ''
      : t('series.winner_title', {
          name: series.name,
          round: series.round_name || t('series.round_number', { number: series.round_number }),
        }),
  );
  /** How high the card and the list are, to draw them smaller where they
   * have less room. */
  const cardHeight = $derived(
    cardNeeds({
      lane: winner.lane !== null,
      picture: winner.car?.photo != null,
      record: record !== null,
      series: seriesRows.length,
    }),
  );
  const listHeight = $derived(listNeeds(podium.entries.length));
  const ownRow = (id: number) => ownSeries.includes(id);

  const recordText = $derived(
    record === null
      ? null
      : t('winner.track_record_text', {
          time: formatLapTime(record.time_ms),
          previous: formatLapTime(record.previous_ms),
        }),
  );
</script>

{#snippet seriesTile()}
  <div class="tile series-tile">
    <div class="label">{seriesTitle}</div>
    <ol class="series-rows">
      {#each seriesRows as row (row.id)}
        <li class:own={ownRow(row.id)}>
          <span class="mono pos">{row.place}</span>
          <span class="series-name">{shownName(row)}</span>
          <span class="mono points">{row.points}</span>
          <span class="mono gained">
            {row.gained === null ? '' : t('series.gained', { points: row.gained })}
          </span>
        </li>
      {/each}
    </ol>
  </div>
{/snippet}

<ResultFrame
  heading={evening && eveningName(evening, t)}
  session={sessionTitle(snapshot, t)}
  badge={t('status.over')}
  clock={clockText(raceClock(snapshot))}
  {vintage}
  {trackLogo}
  {showLogo}
  trackName={snapshot.track.name}
  {footer}
>
  <Confetti colors={[color(winner), 'var(--gold)', 'var(--accent)', 'var(--fastest)']} />

  {#if layout === 'podium'}
    <ResultPodium
      {podium}
      {lanes}
      trackLanes={snapshot.track.lanes}
      {drivers}
      {metreDigits}
      crown={title}
      {t}
    />

    {#if (!qualifying && fastest) || record || series}
      <div class="facts">
        {#if !qualifying && fastest}
          <div class="tile">
            <div class="label">{t('winner.fastest_lap')}</div>
            <div class="fact">
              <span class="value mono fastest">{formatLapTime(fastest.best_lap_ms)}</span>
              <span>{name(fastest)}</span>
            </div>
          </div>
        {/if}
        {#if record}
          <div class="tile">
            <div class="label">{t('winner.track_record')}</div>
            <div class="fact">
              <span class="value mono gold">{formatLapTime(record.time_ms)}</span>
              <span>
                {recordName(record, podium, t)} ·
                {t('winner.record_previous', { time: formatLapTime(record.previous_ms) })}
              </span>
            </div>
          </div>
        {/if}
        {#if series}
          {@render seriesTile()}
        {/if}
      </div>
    {/if}
  {:else}
    <div class="split parts">
      <section
        class="hero"
        class:own={own(winner)}
        style:--lane-color={color(winner)}
        style:--needs={cardHeight}
      >
        <div class="hero-top">
          <div class="hero-who">
            <div class="crown"><Trophy aria-hidden="true" />{title}</div>
            <div class="hero-name">
              <DriverName name={entryViewName(winner, drivers, t)} least={0.2} />
            </div>
            {#if winner.lane !== null}
              <div class="label">{laneNumber(t, winner.lane + 1)}</div>
            {/if}
          </div>
          {#if winner.driver?.photo && !winner.car?.photo}
            <img class="hero-photo" src={winner.driver.photo} alt="" />
          {/if}
          <div class="hero-position mono">P1</div>
        </div>
        {#if winner.car?.photo}
          <div class="pictures">
            {#if winner.driver?.photo}
              <img class="hero-photo" src={winner.driver.photo} alt="" />
            {/if}
            <img class="car-image" src={winner.car.photo} alt="" />
          </div>
        {/if}
        <div class="tiles" class:two={twoTiles} style:--share={tileShare}>
          {#if qualifying}
            <div class="tile">
              <div class="label">{t('view.best_lap')}</div>
              <div class="value mono fastest">{formatLapTime(winner.best_lap_ms)}</div>
            </div>
          {:else}
            <div class="tile">
              <div class="label">{t('winner.total_time')}</div>
              <div class="value mono">{formatLapTime(winner.time_ms)}</div>
            </div>
          {/if}
          {#if podium.ranking !== 'consistency'}
            <div class="tile" class:double={longMargin}>
              <div class="label">{t('winner.margin')}</div>
              <div class="value mono">{margin}</div>
            </div>
          {/if}
          <div class="tile">
            <div class="label">{t('winner.laps')}</div>
            <div class="value mono">
              <LapsCount laps={winner.laps} metreLap={winner.metre_lap} digits={metreDigits} {t} />
            </div>
          </div>
          {#if !qualifying}
            <div class="tile">
              <div class="label">{t('view.best_lap')}</div>
              <div class="value mono" class:fastest={isFastest(winner)}>
                {formatLapTime(winner.best_lap_ms)}
              </div>
            </div>
            <div class="tile">
              <div class="label">{t('winner.average')}</div>
              <div class="value mono">{formatLapTime(averageLapMs(winner))}</div>
            </div>
          {/if}
        </div>
        {#if recordText}
          <div class="record"><Trophy aria-hidden="true" />{recordText}</div>
        {/if}
        {#if series}
          {@render seriesTile()}
        {/if}
      </section>

      <section
        class="list columns"
        class:wide
        style:--needs={listHeight}
        style:--k={k}
        style:--wide-share={share}
        style:--tall-share={tallShare}
      >
        <h2>{qualifying ? t('winner.grid') : t('winner.standings')}</h2>
        <div class="row head">
          <span>{t('winner.position')}</span>
          <span>{t('winner.lane')}</span>
          <span>{t('view.driver')}</span>
          <span>{t('view.laps_short')}</span>
          <span class="right">
            {t(podium.ranking === 'consistency' ? 'winner.total_time' : 'view.gap')}
          </span>
        </div>
        {#each podium.entries as entry (entry.position)}
          <div
            class="row"
            class:first={entry === winner}
            class:own={own(entry)}
            style:--lane-color={color(entry)}
          >
            <span class="pos">{entry.position}</span>
            <span>
              {#if entry.lane !== null}<span class="chip">{entry.lane + 1}</span>{/if}
            </span>
            <span class="row-who">
              <span class="row-name"><DriverName name={entryViewName(entry, drivers, t)} /></span>
              {#if entry.car?.photo}
                <img class="car-image" src={entry.car.photo} alt="" />
              {/if}
            </span>
            <span class="mono number">
              <LapsCount laps={entry.laps} metreLap={entry.metre_lap} digits={metreDigits} {t} />
            </span>
            <span class="right">
              <span class="mono number">{listGap(entry)}</span>
              <span class="row-best">
                {t('winner.best')}
                <span class="mono" class:fastest={isFastest(entry)}>
                  {formatLapTime(entry.best_lap_ms)}
                </span>
              </span>
            </span>
          </div>
        {/each}
      </section>
    </div>
  {/if}

  {#if evening && evening.running === null}
    <p class="evening-next">{nextSectionText(evening, t)}</p>
  {/if}
</ResultFrame>

<style>
  .evening-next {
    margin: 0;
    padding: calc(8 * var(--v)) calc(24 * var(--v));
    text-align: center;
    font-size: calc(28 * var(--v));
    font-weight: 700;
    color: var(--gold);
  }

  .pictures {
    max-width: 100%;
    display: flex;
    align-items: center;
  }

  /* As high as the card has room for. */
  .hero .pictures {
    flex: 0 1 calc(240 * var(--v));
    min-height: 0;
    justify-content: flex-start;
    gap: calc(24 * var(--v));
  }

  .hero .pictures .hero-photo {
    flex: none;
    width: auto;
    height: 100%;
    aspect-ratio: 1;
    box-sizing: border-box;
  }

  .hero .car-image {
    height: 100%;
    --car-image-edge: calc(6 * var(--v));
  }

  .row-who .car-image {
    flex: none;
    height: 1.9em;
    --car-image-edge: calc(2 * var(--v));
  }

  /* The driver of a lane the display chose. */
  .hero.own {
    background: var(--own);
  }

  .facts {
    display: flex;
    justify-content: center;
    gap: calc(16 * var(--v));
  }

  .facts .tile {
    flex: 0 1 calc(500 * var(--v));
  }

  .tile {
    min-width: 0;
    background: var(--surface);
    border: calc(2 * var(--v)) solid var(--card-border);
    border-radius: calc(12 * var(--v));
    padding: calc(14 * var(--v)) calc(20 * var(--v));
  }

  .tile .label {
    font-size: calc(15 * var(--v));
  }

  .fact {
    display: flex;
    align-items: baseline;
    gap: calc(12 * var(--v));
    font-size: calc(18 * var(--v));
  }

  .value {
    font-size: calc(36 * var(--v));
    font-weight: 700;
    white-space: nowrap;
  }

  .hero {
    flex: 1 1 0;
    min-width: 0;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: calc(28 * var(--v));
    padding: calc(32 * var(--v)) calc(36 * var(--v));
    background: var(--surface);
    border-radius: calc(20 * var(--v));
    border: calc(3 * var(--v)) solid var(--card-border);
    border-top: calc(10 * var(--v)) solid var(--lane-color);
  }

  .hero-top {
    display: flex;
    align-items: flex-start;
    gap: calc(24 * var(--v));
  }

  .hero-who {
    flex: 1;
    min-width: 0;
  }

  .hero-name {
    margin: calc(8 * var(--v)) 0;
    font-size: calc(100 * var(--v));
    font-weight: 800;
    letter-spacing: -0.02em;
  }

  .hero-photo {
    width: calc(150 * var(--v));
    height: calc(150 * var(--v));
    border-radius: 50%;
    object-fit: cover;
    border: calc(6 * var(--v)) solid var(--lane-color);
  }

  .hero-position {
    font-size: calc(150 * var(--v));
    font-weight: 800;
    line-height: 0.9;
    padding: 0 calc(12 * var(--v));
    /* The winner's lane, or the colour a theme gives position 1; the
       vintage board's flip digit (--digit-fg) keeps its own. */
    color: var(--digit-fg, var(--leader, var(--lane-color, var(--fg))));
    background: var(--digit-bg);
    border-radius: calc(10 * var(--v));
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    grid-auto-flow: dense;
    gap: calc(16 * var(--v));
  }

  .hero .tile {
    background: var(--bg);
  }

  .tile.double {
    grid-column: span 2;
  }

  .hero .value {
    font-size: calc(40 * var(--v) * var(--share));
  }

  .list {
    --share: var(--wide-share);
    --pad: 18;
    --columns: calc((40 + var(--edge)) * var(--v)) calc(44 * var(--v)) minmax(0, 1fr)
      minmax(calc(60 * var(--share) * var(--v)), max-content)
      minmax(calc((120 + var(--edge)) * var(--share) * var(--v)), max-content);
    column-gap: calc(12 * var(--v));
  }

  /* Room for the cars' images and long numbers, so that the names keep
     theirs. */
  .list.wide {
    flex-basis: calc(630 * var(--v));
  }

  .row-who {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: calc(12 * var(--v));
    min-width: 0;
  }

  .row-name {
    flex: 1;
    min-width: 0;
    font-weight: 600;
  }

  /* Below the gap, as the last name is below the first. */
  .row-best {
    display: block;
    font-size: 0.68em;
    color: var(--muted);
  }

  .series-rows {
    list-style: none;
    margin: calc(6 * var(--v)) 0 0;
    padding: 0;
    font-size: calc(18 * var(--v));
  }

  .series-rows li {
    display: grid;
    grid-template-columns: 2em minmax(0, 1fr) auto 3.5em;
    gap: calc(10 * var(--v));
    align-items: baseline;
    padding: calc(2 * var(--v)) calc(6 * var(--v));
    border-radius: calc(6 * var(--v));
  }

  .series-rows li.own {
    background: var(--own);
  }

  .series-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }

  .series-rows .points {
    font-weight: 700;
  }

  .series-rows .gained {
    color: var(--muted);
    text-align: right;
  }

  .hero .series-tile {
    background: var(--bg);
  }

  /* Side by side each is drawn smaller where it is higher than the room
     between the header and what stands below (lib/views/winnerCard.ts). */
  @media (orientation: landscape) {
    .parts {
      --whole: var(--v);
      container-type: size;
    }

    .parts > .hero,
    .parts > .list {
      --v: min(var(--whole), 100cqh / var(--needs));
    }

    /* Down the first column, then the second. */
    .hero .series-rows {
      columns: 2;
      column-gap: calc(24 * var(--v));
      font-size: calc(20 * var(--v));
    }

    .hero .series-rows li {
      break-inside: avoid;
    }
  }

  /* Taller than wide (a phone): the parts stack. */
  @media (orientation: portrait) {
    .hero {
      flex: none;
    }

    .tiles {
      --share: 1 !important;
    }

    .tiles.two {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .list {
      --share: var(--tall-share);
    }

    .facts {
      flex-direction: column;
      align-items: stretch;
    }

    .facts .tile {
      flex: none;
    }
  }
</style>
