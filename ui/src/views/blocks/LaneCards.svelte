<script lang="ts">
  // The cards of the TV big screen: one large card per lane, in lane order,
  // filling the room the view leaves them. The cards scale with their own
  // size, so that 1 to 16 lanes fit. As the block `lane-cards`, its
  // settings may leave out parts of a card (`parts`); the TV big screen
  // shows them all.
  import { tireWeather } from '../../lib/tires';
  import { isRace } from '../../lib/protocol';
  import ConsumptionLine from '../../ConsumptionLine.svelte';
  import FuelBar from '../../FuelBar.svelte';
  import TireBar from '../../TireBar.svelte';
  import { formatLapTime } from '../../lib/format';
  import { laneName } from '../../lib/lanes';
  import { penaltyBadges } from '../../lib/penalties';
  import { pitBadge } from '../../lib/pits';
  import { changeBadge } from '../../lib/teams';
  import type { ViewProps } from '../../lib/views/props';
  import { gridColumns, hasBothPictures } from '../../lib/views/layout';
  import { anyLastName, laneViewName } from '../../lib/views/names';
  import { formatSpeed, lapSpeeds } from '../../lib/views/speed';
  import { offMeanText, raceGapText, viewRows } from '../../lib/views/standings';
  import DriverName from '../DriverName.svelte';
  import FinishMark from '../FinishMark.svelte';
  import LaneStartMark from '../LaneStartMark.svelte';
  import { raceMark } from '../../lib/knockout';
  import { laneStart } from '../../lib/startLights';
  import { allCardParts, type LaneCardParts } from '../../lib/blocks/laneCards';

  let {
    snapshot,
    lanes,
    speed,
    t,
    parts = allCardParts,
  }: Pick<ViewProps, 'snapshot' | 'lanes' | 'speed' | 't'> & {
    /** The parts of a card shown; all unless given. */
    parts?: Readonly<LaneCardParts>;
  } = $props();

  const rows = $derived(viewRows(snapshot.standings, lanes, snapshot.kind));
  const row = (lane: number) => rows.find((entry) => entry.lane === lane);
  const totalLaps = $derived(
    isRace(snapshot.kind) && snapshot.mode.kind === 'laps' && !snapshot.knockout
      ? snapshot.mode.laps
      : null,
  );
  const columns = $derived(gridColumns(lanes.length));
  const pictured = $derived(parts.pictures && hasBothPictures(snapshot.track.lanes, lanes));
  const hold = $derived(anyLastName(snapshot, lanes));
  const ranked = $derived(snapshot.state !== 'setup');
</script>

<div class="cards" style:--columns={columns}>
  {#each lanes as lane (lane)}
    {@const entry = row(lane)}
    {@const info = snapshot.track.lanes[lane]}
    {@const speeds = lapSpeeds(snapshot, lane, entry, speed)}
    {@const start = laneStart(snapshot, lane)}
    <div class="slot">
      <section class="card" class:pictured style:--lane-color={info.color}>
        {#if entry && raceMark(entry)}<div class="finish">
            <FinishMark mark={raceMark(entry) ?? undefined} {t} />
          </div>{:else if start}<div class="finish">
            <LaneStartMark {start} {t} />
          </div>{/if}
        <div class="top">
          <div class="who">
            {#if parts.pictures && (info.driver?.photo || info.car?.photo)}
              <div class="pictures">
                {#if info.driver?.photo}
                  <img class="photo" src={info.driver.photo} alt="" />
                {/if}
                {#if info.car?.photo}
                  <img class="car-image" src={info.car.photo} alt="" />
                {/if}
              </div>
            {/if}
            <div class="names">
              <!-- Lines stay when empty, so that all cards line up. -->
              <div class="label">
                {info.driver ? laneName(snapshot.track.lanes, lane, t) : ' '}
              </div>
              <div class="name"><DriverName name={laneViewName(snapshot, lane, t)} {hold} /></div>
              <div class="car">
                {info.car?.name ?? ' '}
              </div>
            </div>
          </div>
          {#if ranked && entry}
            <div class="position mono" class:leader={entry.position === 1}>P{entry.position}</div>
          {/if}
        </div>

        <div class="numbers">
          <div>
            <div class="label">{t('view.lap')}</div>
            <div class="lap mono">
              {entry?.laps ?? 0}{#if totalLaps !== null}<span class="total">
                  / {totalLaps}
                </span>{/if}{#if entry?.metre_lap != null}<span class="total">
                  + {entry.metre_lap}
                </span>{/if}
            </div>
          </div>
          <div>
            <div class="label">{t('view.last_lap')}</div>
            <div class="last mono">{formatLapTime(entry?.last_lap_ms ?? null)}</div>
            {#if speeds}
              <div class="speed mono">{formatSpeed(speeds.last)} {t('view.kmh')}</div>
            {/if}
          </div>
        </div>

        {#if parts.tiles}
          <div class="tiles">
            <div class="tile">
              <div class="label">{t('view.best_lap')}</div>
              <div
                class="value mono"
                class:fastest={entry?.fastest}
                class:personal={entry && !entry.fastest && entry.best_lap_ms !== null}
              >
                {formatLapTime(entry?.best_lap_ms ?? null)}
              </div>
              {#if speeds}
                <div class="speed mono">{formatSpeed(speeds.best)} {t('view.kmh')}</div>
              {/if}
            </div>
            <div class="tile">
              <div class="label">{t(entry?.consistency ? 'view.spread' : 'view.gap')}</div>
              <div class="value mono">{(entry && raceGapText(snapshot.kind, entry, t)) || '–'}</div>
              {#if entry?.consistency && entry.consistency.last_off_mean_ms !== null}
                <div class="speed mono">
                  {t('view.last_off_mean', {
                    time: offMeanText(entry.consistency.last_off_mean_ms),
                  })}
                </div>
              {/if}
              {#if entry && entry.penalty_ms > 0}
                <div class="penalty">
                  {t('standing.penalty', { time: formatLapTime(entry.penalty_ms) })}
                </div>
              {/if}
              {#if entry}
                {#each penaltyBadges(entry, t) as badge (badge)}
                  <div class="penalty">{badge}</div>
                {/each}
                {#if pitBadge(entry, t)}
                  <div class="pits">{pitBadge(entry, t)}</div>
                {/if}
                {#if changeBadge(entry, t)}
                  <div class="pits">{changeBadge(entry, t)}</div>
                {/if}
              {/if}
            </div>
          </div>
        {/if}
        {#if parts.gauges && entry?.fuel}
          <div class="fuel"><FuelBar fuel={entry.fuel} {t} label /></div>
          {#if entry.fuel.consumption}
            <div class="fuel-use">
              <ConsumptionLine consumption={entry.fuel.consumption} kind="fuel" {t} />
            </div>
          {/if}
        {/if}
        {#if parts.gauges && entry?.tires}
          <div class="fuel">
            <TireBar
              tires={entry.tires}
              rules={snapshot.tires}
              weather={tireWeather(snapshot)}
              {t}
              label
            />
          </div>
          {#if entry.tires.consumption}
            <div class="fuel-use">
              <ConsumptionLine consumption={entry.tires.consumption} kind="tires" {t} />
            </div>
          {/if}
        {/if}
      </section>
    </div>
  {/each}
</div>

<style>
  .cards {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    grid-auto-rows: minmax(0, 1fr);
    gap: calc(24 * var(--v));
  }

  .slot {
    container-type: size;
    min-width: 0;
    min-height: 0;
  }

  .card {
    /* One pixel of a lane card in the draft: 748 wide, but its content
       needs only about 640; as high as a name of two lines and the tank
       gauge need. */
    --u: min(100cqw / 640, 100cqh / 540);
    position: relative;
    height: 100%;
    box-sizing: border-box;
    overflow: hidden;
    background: var(--surface);
    border-radius: calc(20 * var(--u));
    border-top: calc(10 * var(--u)) solid var(--lane-color);
    /* At the top with room for the finish mark. */
    padding: calc(52 * var(--u)) calc(36 * var(--u)) calc(32 * var(--u));
    display: flex;
    flex-direction: column;
    gap: calc(24 * var(--u));
  }

  .finish {
    position: absolute;
    inset: 0 0 auto;
    --finish-size: calc(32 * var(--u));
  }

  .top {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: calc(16 * var(--u));
  }

  .who {
    display: flex;
    align-items: center;
    gap: calc(20 * var(--u));
    min-width: 0;
  }

  .photo {
    width: calc(96 * var(--u));
    height: calc(96 * var(--u));
    flex: none;
    border-radius: 50%;
    object-fit: cover;
    border: calc(3 * var(--u)) solid var(--lane-color);
  }

  .pictures {
    flex: none;
    display: flex;
    align-items: center;
    gap: calc(16 * var(--u));
  }

  .car-image {
    /* As high as the photo with its edge. */
    height: calc(102 * var(--u));
    --car-image-edge: calc(3 * var(--u));
  }

  /* No room beside photo and car for the name: the pictures stand above
     it, and the card counts as that much higher. */
  @container (max-aspect-ratio: 8 / 5) {
    .card.pictured {
      --u: min(100cqw / 640, 100cqh / 650);
    }

    .pictured .who {
      flex-direction: column;
      align-items: flex-start;
      gap: calc(14 * var(--u));
    }
  }

  .names {
    max-width: 100%;
    min-width: 0;
  }

  .label {
    font-size: calc(19 * var(--u));
    color: var(--muted);
    font-weight: 600;
    text-transform: uppercase;
    white-space: nowrap;
  }

  .name {
    font-size: calc(48 * var(--u));
    font-weight: 800;
  }

  .car {
    margin-top: calc(4 * var(--u));
    font-size: calc(19 * var(--u));
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .position {
    font-size: calc(110 * var(--u));
    font-weight: 800;
    line-height: 0.9;
    color: var(--lane-color);
  }

  /* The leader, in the colour a theme may give position 1. */
  .position.leader {
    color: var(--leader, var(--lane-color));
  }

  .numbers {
    display: flex;
    gap: calc(40 * var(--u));
    align-items: flex-end;
  }

  .numbers .label {
    font-size: calc(18 * var(--u));
    font-weight: 400;
  }

  .lap {
    font-size: calc(88 * var(--u));
    font-weight: 800;
    line-height: 1;
  }

  .total {
    margin-left: 0.4em;
    font-size: calc(40 * var(--u));
    color: var(--faint);
  }

  .last {
    font-size: calc(64 * var(--u));
    font-weight: 700;
    line-height: 1.1;
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: calc(16 * var(--u));
  }

  .tile {
    background: var(--bg);
    border-radius: calc(12 * var(--u));
    padding: calc(14 * var(--u)) calc(18 * var(--u));
    min-width: 0;
  }

  .fuel {
    font-size: calc(18 * var(--u));
    --fuel-bar-height: calc(22 * var(--u));
  }

  .fuel-use {
    font-size: calc(15 * var(--u));
  }

  .penalty {
    font-size: calc(15 * var(--u));
    color: var(--highlight);
  }

  .pits {
    font-size: calc(15 * var(--u));
    color: var(--muted);
  }

  .speed {
    font-size: calc(18 * var(--u));
    color: var(--muted);
  }

  .tile .label {
    font-size: calc(15 * var(--u));
    font-weight: 400;
  }

  .value {
    font-size: calc(32 * var(--u));
    font-weight: 700;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .fastest {
    color: var(--fastest);
  }

  .personal {
    color: var(--personal-best);
  }
</style>
