<script lang="ts">
  // The boards of the lane boards: a grey board per lane shown with a light
  // field per value, one row below the other, each captioned upright on its
  // left. Every board has the same rows, those the run uses, so that they
  // line up across the lanes, also where a lane has nothing to show in one;
  // a lane without a driver keeps its board with empty fields. The boards
  // share the block's field as they come out largest (`boardGrid`), and
  // each row grows with the height left. The block `lane-boards`, between
  // `boards-header` and `boards-footer`.
  import type { Attachment } from 'svelte/attachments';
  import TireType from '../../TireType.svelte';
  import { shownName, shownTeam } from '../../lib/driverNames';
  import { formatCountdown, formatLapTime } from '../../lib/format';
  import { fuelState } from '../../lib/fuel';
  import { raceMark } from '../../lib/knockout';
  import { isDriven, laneLabel, laneName, laneNumber } from '../../lib/lanes';
  import { penaltyBadges } from '../../lib/penalties';
  import type { Fuel, Lane, Tires } from '../../lib/protocol';
  import { gapLabel } from '../../lib/session';
  import { laneStart } from '../../lib/startLights';
  import { tireState, tiresWear, tireTypeKey, tireWeather, wrongTires } from '../../lib/tires';
  import { formatRunning, RunningLaps, watchesTick } from '../../lib/views/chrono';
  import { carAhead, formatDelta, lapDelta, lapTarget, recentLaps } from '../../lib/views/cockpit';
  import {
    boardContent,
    boardGrid,
    boardRows,
    captionShare,
    recentCount,
    rowHeight,
    splitRows,
    textShare,
    type BoardRow,
  } from '../../lib/views/laneBoards';
  import { oneLine } from '../../lib/views/names';
  import type { ViewProps } from '../../lib/views/props';
  import { formatSpeed, lapSpeeds } from '../../lib/views/speed';
  import {
    fastestTime,
    offMeanText,
    raceGapText,
    spreadText,
    viewRows,
    type ViewRow,
  } from '../../lib/views/standings';
  import { lapsWithMetreLap, runMetreLapDigits } from '../../lib/metreLaps';
  import LapsCount from '../../LapsCount.svelte';
  import { deltaToAverage } from '../../lib/views/vintage';
  import BoardMeter from '../BoardMeter.svelte';
  import DriverName from '../DriverName.svelte';
  import FinishMark from '../FinishMark.svelte';
  import GhostBar from '../GhostBar.svelte';
  import LaneStartMark from '../LaneStartMark.svelte';

  let {
    snapshot,
    lanes,
    speed,
    ghost = null,
    t,
  }: Pick<ViewProps, 'snapshot' | 'lanes' | 'speed' | 'ghost' | 't'> = $props();

  const rows = $derived(
    viewRows(snapshot.standings, lanes, snapshot.kind, snapshot.qualifying?.plan),
  );
  const metreDigits = $derived(runMetreLapDigits(snapshot));
  const fastest = $derived(fastestTime(snapshot.standings, snapshot.qualifying?.plan));
  const target = $derived(
    lapTarget(snapshot.kind, snapshot.mode, snapshot.qualifying.length, snapshot.knockout),
  );
  const ranked = $derived(snapshot.state !== 'setup');
  const weather = $derived(tireWeather(snapshot));

  /** The size of the grid and the gap between its cells, in CSS pixels. */
  let room = $state({ width: 0, height: 0, gap: 0 });
  const measure: Attachment<HTMLElement> = (element) => {
    const observer = new ResizeObserver(([entry]) => {
      const gap = parseFloat(getComputedStyle(element).rowGap);
      room = {
        width: entry.contentRect.width,
        height: entry.contentRect.height,
        gap: Number.isFinite(gap) ? gap : 0,
      };
    });
    observer.observe(element);
    return () => observer.disconnect();
  };
  const content = $derived(boardContent(snapshot, rows, ghost !== null));
  const grid = $derived(boardGrid(lanes.length, room.width, room.height, room.gap, content));
  const narrow = $derived(grid.narrow);
  /** The rows of a board: in one stack, or in two halves. */
  const stacks = $derived.by(() => {
    const all = boardRows(content, narrow);
    return grid.split ? splitRows(all) : [all];
  });

  // The lap under way, timed here from the snapshots as the chronograph
  // does, but written down only ten times a second.
  const TICK_MS = 100;
  const running = new RunningLaps();
  let now = $state(performance.now());
  $effect(() => {
    running.observe(snapshot, performance.now());
    now = performance.now();
  });
  const ticking = $derived(watchesTick(snapshot.state));
  $effect(() => {
    if (!ticking) return;
    const timer = setInterval(() => (now = performance.now()), TICK_MS);
    return () => clearInterval(timer);
  });

  /** The lap under way of `entry`; a dash while none is. */
  function runningText(entry: ViewRow): string {
    const own = standing(entry.lane);
    const reading = own ? running.reading(own, now) : null;
    return reading === null || reading.last ? '–' : formatRunning(reading.ms);
  }

  const standing = (lane: number) => snapshot.standings.find((entry) => entry.lane === lane);

  /** The mark of a lap time: the fastest of all lanes, the driver's own
   * best, or far slower. */
  const lastMark = (entry: ViewRow) =>
    entry.newBest ? (entry.fastest ? 'fastest' : 'personal') : null;

  /** A driver's name on one line, the year of birth never cut. */
  const driverName = ({ name, birth_year }: NonNullable<Lane['driver']>) => ({
    ...oneLine(name),
    ...(birth_year == null ? {} : { year: birth_year }),
  });

  const lapsLeft = (count: number) =>
    t(narrow ? 'boards.laps_left_short' : 'boards.laps_left', { count });

  function fuelText(fuel: Fuel, refuel: Lane['refuel']): string {
    if (fuel.refuelling) return t('cockpit.fuel_refuelling');
    const left = lapsLeft(fuel.laps_left);
    if (refuel === 'none') return fuel.empty ? t('boards.empty') : left;
    const call = t(narrow ? 'boards.refuel' : `boards.refuel.${refuel}`);
    if (fuel.empty) return call;
    return fuel.low ? `${call} ${t('boards.laps_left_short', { count: fuel.laps_left })}` : left;
  }

  function tiresText(tires: Tires): string {
    const { note } = tireState(tires, snapshot.tires);
    const parts = [narrow ? '' : t(tireTypeKey(tires))];
    if (wrongTires(tires, weather)) parts.push(t(narrow ? 'boards.wrong_tires' : 'tires.wrong'));
    else if (note) parts.push(t(note));
    else if (tires.consumption) parts.push(lapsLeft(tires.consumption.laps_left));
    return parts.filter(Boolean).join(' · ');
  }

  /** The car ahead: its lane, which a long name never cuts, and its driver. */
  const aheadText = (lane: number) =>
    snapshot.track.lanes[lane]?.driver
      ? `${laneNumber(t, lane + 1)} · ${laneLabel(snapshot.track.lanes, lane, t)}`
      : laneLabel(snapshot.track.lanes, lane, t);

  const penaltyText = (entry: ViewRow) =>
    [
      entry.penalty_ms > 0 ? `+${formatLapTime(entry.penalty_ms)}` : null,
      ...penaltyBadges(entry, t),
    ]
      .filter(Boolean)
      .join(' · ');

  function pitsText(entry: ViewRow): string {
    const count = entry.pit_stops;
    const open = entry.pit_stops_open ?? 0;
    const made = t('boards.pits', { count });
    if (open > 0) return `${made} · ${t('boards.pits_open', { count: open })}`;
    return entry.pit_stops_open === 0 ? `${made} ✓` : made;
  }

  const captions = $derived({
    title: '',
    position: t('boards.position'),
    time: t('boards.lap_time'),
    now: t('boards.now'),
    ghost: t('boards.ghost'),
    laps: t('boards.laps'),
    gap: t(rows.some((entry) => entry.consistency) ? 'view.spread' : 'view.gap'),
    best: '',
    recent: t('boards.recent'),
    fuel: t('boards.fuel'),
    tires: t('tires.label'),
    penalty: t('boards.penalty'),
    pits: t('boards.pits_caption'),
    change: t('boards.change'),
    driver: t('boards.driver'),
    car: t('boards.car'),
  } satisfies Record<BoardRow, string>);

  const photos = $derived(lanes.some((lane) => snapshot.track.lanes[lane]?.driver?.photo));
  const cars = $derived(!narrow && lanes.some((lane) => snapshot.track.lanes[lane]?.car?.photo));
</script>

{#snippet gapField(entry: ViewRow | undefined, lane: number)}
  {@const gap = entry ? raceGapText('race', entry, t) : ''}
  {@const value = gap || (entry && (entry.laps > 0 || ranked) ? '–' : '')}
  <!-- Between the heats there are no gaps, so none to the car ahead. -->
  {@const ahead = gap && ranked ? carAhead(snapshot.standings, lane) : null}
  <div class="field stack">
    <b class="gap" style:--share={textShare(value, 8)}>{value}</b>
    {#if entry?.consistency}
      <span class="sub">
        {entry.consistency.last_off_mean_ms === null
          ? ''
          : t('boards.off_mean', { time: offMeanText(entry.consistency.last_off_mean_ms) })}
      </span>
    {:else if ahead?.gap}
      <span class="sub">{t('boards.ahead', { gap: gapLabel(ahead.gap, t) })}</span>
      <span class="sub ahead">
        <DriverName name={oneLine(aheadText(ahead.lane))} lines={1} />
      </span>
    {/if}
  </div>
{/snippet}

{#snippet pitsField(entry: ViewRow | undefined)}
  <div class="field small pits-field" class:bad={(entry?.pit_stops_open ?? 0) > 0}>
    {#if entry}<DriverName name={oneLine(pitsText(entry))} lines={1} />{/if}
  </div>
{/snippet}

{#snippet boardRow(
  name: BoardRow,
  lane: number,
  info: Lane | undefined,
  entry: ViewRow | undefined,
)}
  {@const own = entry ? standing(lane) : undefined}
  {@const speeds = entry ? lapSpeeds(snapshot, lane, entry, speed) : null}
  <div class="row {name}" style:--height={rowHeight(name, narrow)}>
    {#if name === 'best'}
      <div class="best-caption">
        {t(narrow ? 'boards.best_caption_short' : 'boards.best_caption')}
      </div>
    {:else}
      <div class="caption" style:--share={captionShare(name, captions[name], narrow)}>
        <span>{captions[name]}</span>
      </div>
    {/if}
    {#if name === 'title'}
      {@const mark = entry ? raceMark(entry) : null}
      {@const start = laneStart(snapshot, lane)}
      <div class="title-fields" class:marked={mark} class:below={narrow && !mark && start}>
        <div class="field lane-title">
          <div class="wide-text">
            <DriverName name={oneLine(laneName(snapshot.track.lanes, lane, t))} lines={1} />
          </div>
        </div>
        {#if mark}
          <div class="mark"><FinishMark {mark} {t} /></div>
        {:else if start}
          <div class="mark starting"><LaneStartMark {start} {t} /></div>
        {/if}
      </div>
    {:else if name === 'position'}
      {#if photos}
        <div class="field picture">
          {#if info?.driver?.photo}<img src={info.driver.photo} alt="" />{/if}
        </div>
      {/if}
      <div class="field place" class:first={ranked && entry?.position === 1}>
        <b>{ranked ? entry?.position : ''}</b>
      </div>
      {#if cars}
        <div class="field picture">
          {#if info?.car?.photo}<img src={info.car.photo} alt="" />{/if}
        </div>
      {/if}
    {:else if name === 'time'}
      {@const time = entry ? formatLapTime(entry.last_lap_ms) : ''}
      {@const delta = own ? lapDelta(own) : null}
      <div class="field stack">
        <b class="last mark-{entry && lastMark(entry)}" style:--share={textShare(time, 6)}>
          {time}
        </b>
        <span class="sub">
          {#if delta !== null && own?.previous_best_lap_ms != null}
            <span class:good={delta < 0} class:bad={delta > 0}>{formatDelta(delta)}</span>
            {#if !narrow}
              <span class="against">
                {t(delta < 0 ? 'boards.best_before' : 'boards.to_best', {
                  time: formatLapTime(own.previous_best_lap_ms),
                })}
              </span>
            {/if}
          {/if}
          {#if speeds?.last}<span>{formatSpeed(speeds.last)} {t('view.kmh')}</span>{/if}
        </span>
      </div>
    {:else if name === 'now'}
      {@const average = own ? deltaToAverage(own) : null}
      <div class="field" title={t('chrono.running_lap')}>
        {#if entry}<small>{t('boards.running')}</small>{runningText(entry)}{/if}
      </div>
      <div class="field" title={t('vintage.to_average')}>
        {#if entry}
          <small>{t(narrow ? 'boards.average_short' : 'boards.average')}</small>
          {#if average === null}–{:else}
            <span class:good={average < 0} class:bad={average > 0}>
              {formatDelta(Math.round(average * 1_000))}
            </span>
          {/if}
        {/if}
      </div>
    {:else if name === 'ghost'}
      <div class="field ghost-field">
        {#if ghost && entry}<GhostBar {snapshot} {lane} {ghost} {t} />{/if}
      </div>
    {:else if name === 'laps'}
      {@const laps = entry ? lapsWithMetreLap(entry.laps, entry.metre_lap, metreDigits) : ''}
      {@const more = entry && target !== null ? `/ ${target}` : ''}
      <div class="field laps-field" style:--share={textShare(laps + more, 8)}>
        <b>
          {#if entry}
            <LapsCount laps={entry.laps} metreLap={entry.metre_lap} digits={metreDigits} {t} />
          {/if}
        </b>
        {#if more}<span class="more">{more}</span>{/if}
      </div>
      {#if content.gap && !narrow}
        <div class="caption beside"><span>{captions.gap}</span></div>
        {@render gapField(entry, lane)}
      {/if}
    {:else if name === 'gap'}
      {@render gapField(entry, lane)}
    {:else if name === 'best'}
      {@const best = entry ? formatLapTime(entry.best_lap_ms) : ''}
      <div class="field best-time">
        <b class:mark-fastest={entry?.fastest} style:--share={textShare(best, 7)}>{best}</b>
        {#if speeds?.best && !narrow}
          <span class="sub">{formatSpeed(speeds.best)} {t('view.kmh')}</span>
        {/if}
      </div>
      <div class="field"><b>{own?.best_lap_number ?? ''}</b></div>
    {:else if name === 'recent'}
      {@const laps = own ? recentLaps(own, fastest).slice(0, -1).reverse() : []}
      {#each { length: recentCount(narrow) }, index}
        {@const lap = laps[index]}
        <div class="field stack">
          {#if lap}
            {@const time = formatLapTime(lap.ms)}
            <span
              class="mark-{lap.mark}"
              style:--share={textShare(time, 6)}
              title={lap.mark === 'off-pace' ? t('laps.off_pace') : undefined}
            >
              {time}
            </span>
            <small>{t('cockpit.lap_short', { lap: lap.lap })}</small>
          {/if}
        </div>
      {/each}
    {:else if name === 'fuel'}
      {#if entry?.fuel}
        <BoardMeter
          kind="fuel"
          percent={entry.fuel.percent}
          level={fuelState(entry.fuel).level}
          text={fuelText(entry.fuel, info?.refuel ?? 'start_finish')}
          label={t('cockpit.fuel')}
          working={entry.fuel.refuelling}
          consumption={entry.fuel.consumption}
          {t}
        />
      {:else}
        <div class="field"></div>
      {/if}
    {:else if name === 'tires'}
      {#if entry?.tires}
        {@const tires = entry.tires}
        {#if tiresWear(snapshot.tires)}
          <BoardMeter
            kind="tires"
            percent={tires.percent}
            level={tireState(tires, snapshot.tires).level}
            text={tiresText(tires)}
            label={t('tires.label')}
            working={tires.changing_ms !== null}
            consumption={tires.consumption}
            {t}
          >
            {#snippet front()}<TireType {tires} {weather} {t} />{/snippet}
          </BoardMeter>
        {:else}
          <!-- Tires without wear: their type alone. -->
          <div class="field tire-only">
            <TireType {tires} {weather} {t} />
            <span class="line"><DriverName name={oneLine(tiresText(tires))} lines={1} /></span>
          </div>
        {/if}
      {:else}
        <div class="field"></div>
      {/if}
    {:else if name === 'penalty'}
      <div class="field small bad" class:urgent={entry?.stop_and_go}>
        {#if entry}<DriverName name={oneLine(penaltyText(entry))} lines={1} />{/if}
      </div>
      {#if content.pits && !narrow}{@render pitsField(entry)}{/if}
    {:else if name === 'pits'}
      {@render pitsField(entry)}
    {:else if name === 'change'}
      <div class="field small left" class:bad={(entry?.next_change?.in_ms ?? Infinity) <= 60_000}>
        {#if entry?.next_change}
          <b>{formatCountdown(entry.next_change.in_ms)}</b>
          <span class="line">
            <DriverName name={oneLine(shownName(entry.next_change.driver))} lines={1} />
          </span>
        {/if}
      </div>
    {:else if name === 'driver'}
      <div class="field left" class:with-team={info?.team}>
        {#if info?.driver}
          <span class="line"><DriverName name={driverName(info.driver)} lines={1} /></span>
        {:else if info?.driver_unknown && !info.team}
          <span class="line"><DriverName name={oneLine(t('driver.unknown'))} lines={1} /></span>
        {/if}
        {#if info?.team}
          <span class="line team">
            <DriverName name={oneLine(shownTeam(info.team, info.drivers))} lines={1} />
          </span>
        {/if}
      </div>
    {:else if name === 'car'}
      <div class="field left">
        <span class="line"><DriverName name={oneLine(info?.car?.name ?? '')} lines={1} /></span>
      </div>
    {/if}
  </div>
{/snippet}

<div
  class="boards boards-part"
  class:narrow
  style:--columns={grid.columns}
  style:--rows={grid.rows}
  style:--u="{grid.unit}px"
  {@attach measure}
>
  {#each lanes as lane (lane)}
    {@const info = snapshot.track.lanes[lane]}
    {@const listed = rows.find((row) => row.lane === lane)}
    <!-- A lane nobody drives on has nothing to show. -->
    {@const entry = isDriven(info) || (listed && listed.laps > 0) ? listed : undefined}
    <section class="board" class:split={grid.split} style:--lane-color={info?.color}>
      {#each stacks as stack, index (index)}
        <div class="stack-rows">
          {#each stack as name (name)}
            {@render boardRow(name, lane, info, entry)}
          {/each}
        </div>
      {/each}
    </section>
  {/each}
</div>

<style>
  /* The room left in the view's column, or the block's field. */
  .boards {
    flex: 1;
    min-height: 0;
    height: 100%;
    box-sizing: border-box;
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    grid-template-rows: repeat(var(--rows), minmax(0, 1fr));
    gap: calc(15 * var(--v));
  }

  /* The texts on the tank and the tires. */
  .narrow {
    --meter-text: 15;
  }

  .board {
    min-width: 0;
    min-height: 0;
    box-sizing: border-box;
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: minmax(0, 1fr);
    gap: calc(16 * var(--u));
    padding: calc(12 * var(--u)) calc(12 * var(--u)) calc(12 * var(--u)) calc(6 * var(--u));
    background: var(--boards-panel);
    box-shadow: 0 calc(4 * var(--v)) calc(12 * var(--v)) var(--boards-shadow);
  }

  .stack-rows {
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: calc(8 * var(--u));
  }

  /* The rows share the height by their weights, so that they stay in line
     across the boards whatever they hold. */
  .row {
    flex: var(--height) 1 0;
    min-height: 0;
    display: flex;
    gap: calc(6 * var(--u));
  }

  /* Upright, read from below, on the left of its field. */
  .caption {
    flex: none;
    width: calc(22 * var(--u));
    display: grid;
    place-items: center;
    font-size: calc(13.5 * var(--u) * var(--share, 1));
    font-weight: 600;
    line-height: 1;
    color: var(--boards-caption);
    white-space: nowrap;
  }

  .caption span {
    writing-mode: vertical-rl;
    transform: rotate(180deg);
  }

  .caption.beside {
    width: calc(15 * var(--u));
  }

  .field {
    flex: 1;
    min-width: 0;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: calc(8 * var(--u));
    padding: 0 calc(9 * var(--u));
    background: var(--boards-field);
    font-weight: 800;
    white-space: nowrap;
    overflow: hidden;
  }

  .field b {
    font-weight: 900;
    line-height: 1;
  }

  .field.stack {
    flex-direction: column;
    gap: 0;
  }

  .field.left {
    justify-content: flex-start;
  }

  small,
  .sub {
    font-weight: 600;
    color: var(--boards-soft);
  }

  .sub {
    max-width: 100%;
    display: flex;
    justify-content: center;
    gap: calc(13 * var(--u));
    font-size: calc(17 * var(--u));
    font-weight: 700;
    line-height: 1.25;
  }

  .good {
    color: var(--boards-good);
  }

  .bad {
    color: var(--boards-bad);
  }

  .mark-fastest {
    color: var(--boards-fastest);
  }

  .mark-personal {
    color: var(--boards-good);
  }

  .mark-slow {
    color: var(--boards-slow);
  }

  .mark-off-pace {
    font-style: italic;
    opacity: 0.6;
  }

  /* The lane's name between two stripes in its colour, set wide. */
  .title-fields {
    flex: 1;
    min-width: 0;
    display: flex;
    gap: calc(6 * var(--u));
  }

  .title-fields.below {
    flex-direction: column;
    gap: calc(2 * var(--u));
  }

  .lane-title {
    padding: 0;
    border: solid var(--lane-color);
    border-width: 0 calc(14 * var(--u));
    font-size: calc(38 * var(--u));
    font-weight: 900;
    text-align: center;
  }

  .lane-title :global(.line) {
    line-height: 1.1;
  }

  .below .lane-title {
    font-size: calc(20 * var(--u));
  }

  .wide-text {
    width: 78%;
    transform: scaleX(1.25);
  }

  /* Beside the mark a narrow board has no room for a wide name. */
  .narrow .marked .lane-title {
    font-size: calc(24 * var(--u));
  }

  .narrow .marked .wide-text {
    width: 100%;
    transform: none;
  }

  .mark {
    flex: 1.4;
    min-width: 0;
    display: flex;
    overflow: hidden;
    --finish-size: calc(21 * var(--u));
  }

  .mark.starting {
    --finish-size: calc(13 * var(--u));
  }

  .narrow .mark {
    --finish-size: calc(13.5 * var(--u));
  }

  .below .mark {
    flex: 1;
  }

  .mark :global(.lane-mark) {
    height: 100%;
    padding: 0;
  }

  .place {
    flex: 1.25;
    font-size: calc(76 * var(--u));
  }

  .first {
    box-shadow: inset 0 0 0 calc(5 * var(--u)) var(--boards-yellow);
  }

  /* As wide as a picture of the usual shape is at the row's height, so that
     a wide board gives the rest to the position. */
  .picture {
    position: relative;
    flex: 0 1 auto;
    aspect-ratio: 4 / 3;
    max-width: 29%;
    padding: 0;
  }

  .narrow .picture {
    max-width: 42%;
  }

  .picture img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    /* Whole and centred, whatever its shape. */
    object-fit: contain;
  }

  .last {
    font-size: calc(88 * var(--u) * var(--share));
    letter-spacing: -0.02em;
  }

  .narrow .last {
    font-size: calc(66 * var(--u) * var(--share));
  }

  .against {
    font-weight: 600;
  }

  .now {
    font-size: calc(19 * var(--u));
  }

  .now small {
    font-size: calc(13.5 * var(--u));
  }

  /* The bar's trough stands out from the field it lies in. */
  .ghost-field {
    font-size: calc(15 * var(--u));
    font-weight: 600;
  }

  .ghost-field > :global(.ghost) {
    flex: 1;
    gap: 0.15em;
  }

  .ghost-field :global(.bar) {
    background: var(--boards-panel);
  }

  .ghost-field :global(.against) {
    font-size: 0.85em;
  }

  .ghost-field :global(.gap) {
    font-size: 1.25em;
    line-height: 1.15;
  }

  .narrow .ghost-field :global(.head) {
    flex-wrap: wrap;
    justify-content: center;
    row-gap: 0;
  }

  .narrow .ghost-field :global(.against) {
    flex: 0 0 100%;
    text-align: center;
  }

  .laps-field b {
    --metre-lap-size: calc(30 * var(--u) * var(--share));
    font-size: calc(54 * var(--u) * var(--share));
  }

  .more {
    font-size: calc(24 * var(--u) * var(--share));
    color: var(--boards-soft);
  }

  .gap {
    font-size: calc(33 * var(--u) * var(--share));
  }

  .gap + .sub,
  .sub + .sub {
    font-size: calc(14.5 * var(--u));
    line-height: 1.2;
  }

  .ahead {
    display: block;
    width: 100%;
    text-align: center;
  }

  .best {
    flex-wrap: wrap;
    row-gap: 0;
    padding-left: calc(28 * var(--u));
  }

  .best-caption {
    flex: none;
    width: 100%;
    height: calc(16 * var(--u));
    font-size: calc(13.5 * var(--u));
    font-weight: 600;
    line-height: 1.1;
    text-align: center;
    color: var(--boards-caption);
    white-space: nowrap;
  }

  .best .field {
    height: calc(100% - 16 * var(--u));
    font-size: calc(33 * var(--u));
  }

  .best .field.best-time {
    flex: 1.8;
  }

  .best-time b {
    font-size: calc(33 * var(--u) * var(--share));
  }

  .recent .field {
    padding: 0;
    font-size: calc(21 * var(--u));
    line-height: 1.15;
  }

  .recent .field > span {
    font-size: calc(21 * var(--u) * var(--share));
  }

  .recent small {
    font-size: calc(12.5 * var(--u));
  }

  .tire-only {
    font-size: calc(20 * var(--u));
  }

  .small {
    font-size: calc(19 * var(--u));
  }

  .pits-field {
    flex: 1.25;
  }

  /* A stop-and-go still to serve. */
  .urgent {
    flex: 1.7;
    background: var(--boards-low);
    color: var(--boards-on-fill);
  }

  .line {
    flex: 0 1 auto;
    min-width: 0;
  }

  .driver .field {
    font-size: calc(24 * var(--u));
  }

  /* The driver as wide as the name, the team in the rest. */
  .with-team {
    display: grid;
    grid-template-columns: fit-content(65%) minmax(0, 1fr);
    justify-content: start;
  }

  .team {
    font-size: 0.76em;
    font-weight: 600;
    color: var(--boards-soft);
  }

  .car .field {
    font-size: calc(22 * var(--u));
  }
</style>
