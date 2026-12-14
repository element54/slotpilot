<script lang="ts">
  // The winner screen: once a race, a mini race, a qualifying or a race in
  // heats is over, it covers every race view until race control goes back
  // to setup. Up to three drivers stand on a podium (second, first, third);
  // with more, the winner gets a large card beside the list of all. Sizes
  // follow the 1600 × 900 drafts and scale with the screen; on a screen
  // taller than wide the parts stack. The vintage design shows it in its
  // own paper and brass colours.
  import type { Snippet } from 'svelte';
  import Trophy from '@lucide/svelte/icons/trophy';
  import Logo from '../Logo.svelte';
  import TrackLogo from '../TrackLogo.svelte';
  import { formatLapTime } from '../lib/format';
  import type { MessageKey, Params } from '../lib/i18n';
  import { laneNumber } from '../lib/lanes';
  import type { PodiumEntry, Snapshot } from '../lib/protocol';
  import { sessionTitle } from '../lib/session';
  import { clockText, raceClock } from '../lib/views/clock';
  import {
    averageLapMs,
    fastestEntry,
    gapText,
    initials,
    isOwnEntry,
    podiumLayout,
    podiumSteps,
  } from '../lib/views/podium';

  interface Props {
    snapshot: Snapshot;
    /** The lanes the display chose; `null`: all. Their drivers stand out. */
    lanes: number[] | null;
    vintage?: boolean;
    /** Where the track's logo is served; `null`: none is shown. */
    trackLogo?: string | null;
    /** What stands at the bottom: race control's buttons. */
    footer?: Snippet;
    t: (key: MessageKey, params?: Params) => string;
  }

  let { snapshot, lanes, vintage = false, trackLogo = null, footer, t }: Props = $props();

  /** The footer's height, which the rest makes room for. */
  let footerHeight = $state(0);
  $effect(() => {
    if (!footer) footerHeight = 0;
  });

  const podium = $derived(snapshot.podium!);
  const qualifying = $derived(podium.ranking === 'qualifying');
  const layout = $derived(podiumLayout(podium));
  const winner = $derived(podium.entries[0]);
  const fastest = $derived(fastestEntry(podium));
  const record = $derived(podium.track_record);
  const title = $derived(qualifying ? t('winner.pole') : t('winner.title'));

  const name = (entry: PodiumEntry | null | undefined) =>
    entry?.team ??
    entry?.driver?.name ??
    (entry?.lane != null ? laneNumber(t, entry.lane + 1) : '–');
  const color = (entry: PodiumEntry) =>
    entry.lane !== null
      ? (snapshot.track.lanes[entry.lane]?.color ?? 'var(--accent)')
      : 'var(--accent)';
  const own = (entry: PodiumEntry) => isOwnEntry(entry, lanes, snapshot.track.lanes);
  const isFastest = (entry: PodiumEntry) => !qualifying && fastest === entry;

  /** What stands under a name: the winner's laps and time, the others'
   * gap; in qualifying the best lap. */
  function result(entry: PodiumEntry): string {
    if (qualifying) return formatLapTime(entry.best_lap_ms);
    if (entry === winner) {
      return entry.time_ms === null
        ? t('winner.laps_only', { count: entry.laps })
        : t('winner.laps_time', { count: entry.laps, time: formatLapTime(entry.time_ms) });
    }
    return gapText(entry, podium, t);
  }

  /** The list's last column: the winner's time, else the gap. */
  function listGap(entry: PodiumEntry): string {
    if (entry !== winner) return gapText(entry, podium, t);
    return formatLapTime(qualifying ? entry.best_lap_ms : entry.time_ms);
  }

  const recordText = $derived(
    record === null
      ? null
      : t('winner.track_record_text', {
          time: formatLapTime(record.time_ms),
          previous: formatLapTime(record.previous_ms),
        }),
  );
</script>

<div class="winner" class:vintage style:--footer="{footerHeight}px">
  <header class="view-head">
    <div class="title">
      <Logo height="calc(56 * var(--v))" />
      <TrackLogo src={trackLogo} name={snapshot.track.name} height="calc(56 * var(--v))" />
      <div class="session">{sessionTitle(snapshot, t)}</div>
    </div>
    <div class="title">
      <div class="state-badge">
        <span class="flag" aria-hidden="true"></span>{t('status.over')}
      </div>
      <div class="clock mono">{clockText(raceClock(snapshot))}</div>
    </div>
  </header>

  {#if layout === 'podium'}
    <div class="podium">
      {#each podiumSteps(podium) as { entry, step } (entry.position)}
        <div class="place step-{step}" class:own={own(entry)} style:--lane-color={color(entry)}>
          {#if step === 1}
            <div class="crown"><Trophy aria-hidden="true" />{title}</div>
          {/if}
          <div class="pictures">
            {#if entry.driver?.photo}
              <img class="avatar" src={entry.driver.photo} alt="" />
            {:else if !entry.car?.photo}
              <div class="avatar initials" aria-hidden="true">{initials(name(entry))}</div>
            {/if}
            {#if entry.car?.photo}
              <img class="car-image" src={entry.car.photo} alt="" />
            {/if}
          </div>
          <div class="who">
            {#if entry.lane !== null}
              <div class="label">{laneNumber(t, entry.lane + 1)}</div>
            {/if}
            <div class="name">{name(entry)}</div>
            <div class="result mono">{result(entry)}</div>
          </div>
          <div class="block">
            <div class="digit mono">{entry.position}</div>
            {#if qualifying}
              {#if step !== 1}
                <div class="best"><span class="mono">{gapText(entry, podium, t)}</span></div>
              {/if}
            {:else}
              <div class="best">
                {t('view.best_lap')}
                <span class="mono" class:fastest={isFastest(entry)}>
                  {formatLapTime(entry.best_lap_ms)}
                </span>
              </div>
            {/if}
          </div>
        </div>
      {/each}
    </div>

    {#if (!qualifying && fastest) || record}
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
                {name({ ...winner, lane: record.lane, driver: record.driver })} ·
                {t('winner.record_previous', { time: formatLapTime(record.previous_ms) })}
              </span>
            </div>
          </div>
        {/if}
      </div>
    {/if}
  {:else}
    <div class="split">
      <section class="hero" class:own={own(winner)} style:--lane-color={color(winner)}>
        <div class="hero-top">
          <div class="hero-who">
            <div class="crown"><Trophy aria-hidden="true" />{title}</div>
            <div class="hero-name">{name(winner)}</div>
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
        <div class="tiles">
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
          <div class="tile">
            <div class="label">{t('winner.margin')}</div>
            <div class="value mono">{gapText(podium.entries[1], podium, t)}</div>
          </div>
          <div class="tile">
            <div class="label">{t('winner.laps')}</div>
            <div class="value mono">{winner.laps}</div>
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
      </section>

      <section
        class="list"
        class:pictured={podium.entries.some((entry) => entry.car?.photo)}
        style:--k={Math.min(1, 8 / podium.entries.length)}
      >
        <h2>{qualifying ? t('winner.grid') : t('winner.standings')}</h2>
        <div class="row head">
          <span>{t('winner.position')}</span>
          <span>{t('winner.lane')}</span>
          <span>{t('view.driver')}</span>
          <span>{t('view.laps_short')}</span>
          <span class="right">{t('view.gap')}</span>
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
              <span class="row-text">
                <span class="row-name">{name(entry)}</span>
                <span class="row-best">
                  {t('winner.best')}
                  <span class="mono" class:fastest={isFastest(entry)}>
                    {formatLapTime(entry.best_lap_ms)}
                  </span>
                </span>
              </span>
              {#if entry.car?.photo}
                <img class="car-image" src={entry.car.photo} alt="" />
              {/if}
            </span>
            <span class="mono">{entry.laps}</span>
            <span class="mono right">{listGap(entry)}</span>
          </div>
        {/each}
      </section>
    </div>
  {/if}

  {#if footer}
    <div class="footer" bind:offsetHeight={footerHeight}>{@render footer()}</div>
  {/if}
</div>

<style>
  .winner {
    /* One pixel of the 1600 × 900 draft, in the room the footer leaves. */
    --v: min(100vw / 1600, (100vh - var(--footer)) / 900);
    --gold: var(--highlight);
    --digit-bg: transparent;
    --digit-fg: var(--lane-color);
    --card-border: transparent;
    position: fixed;
    inset: 0;
    z-index: 4;
    box-sizing: border-box;
    padding: calc(32 * var(--v)) calc(40 * var(--v));
    display: flex;
    flex-direction: column;
    gap: calc(24 * var(--v));
    overflow: hidden;
    font-family: var(--font-view);
    background: var(--bg);
    color: var(--fg);
  }

  /* The vintage board's paper, ink and brass. */
  .winner.vintage {
    --bg: var(--vintage-bg);
    --surface: var(--vintage-panel);
    --fg: var(--vintage-ink);
    --muted: var(--vintage-muted);
    --gold: var(--vintage-brass);
    --accent: var(--vintage-brass);
    --digit-bg: var(--vintage-digit);
    --digit-fg: var(--vintage-digit-fg);
    --card-border: var(--vintage-brass);
  }

  .footer {
    flex: none;
    margin-top: auto;
  }

  /* A small chequered flag. */
  .flag {
    width: calc(18 * var(--v));
    height: calc(18 * var(--v));
    background: repeating-conic-gradient(var(--fg) 0 25%, transparent 0 50%) 0 0 /
      calc(12 * var(--v)) calc(12 * var(--v));
  }

  .label {
    font-size: calc(18 * var(--v));
    color: var(--muted);
    font-weight: 600;
    text-transform: uppercase;
    white-space: nowrap;
  }

  .crown {
    display: flex;
    align-items: center;
    gap: calc(10 * var(--v));
    color: var(--gold);
    font-weight: 800;
    font-size: calc(22 * var(--v));
    letter-spacing: 0.14em;
    text-transform: uppercase;
    white-space: nowrap;
  }

  .crown :global(svg) {
    width: calc(30 * var(--v));
    height: calc(30 * var(--v));
  }

  .fastest {
    color: var(--fastest);
  }

  .gold {
    color: var(--gold);
  }

  /* Podium: up to three drivers. */
  .podium {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    gap: calc(24 * var(--v));
  }

  .place {
    flex: 1 1 0;
    max-width: calc(360 * var(--v));
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: calc(14 * var(--v));
    --avatar: calc(100 * var(--v));
    --height: calc(160 * var(--v));
    --digit: calc(90 * var(--v));
    --name: calc(44 * var(--v));
  }

  .place.step-1 {
    flex-grow: 1.22;
    max-width: calc(440 * var(--v));
    --avatar: calc(150 * var(--v));
    --height: calc(280 * var(--v));
    --digit: calc(150 * var(--v));
    --name: calc(60 * var(--v));
  }

  .place.step-2 {
    --avatar: calc(110 * var(--v));
    --height: calc(210 * var(--v));
    --digit: calc(110 * var(--v));
  }

  .avatar {
    width: var(--avatar);
    height: var(--avatar);
    box-sizing: border-box;
    border-radius: 50%;
    border: calc(6 * var(--v)) solid var(--lane-color);
    object-fit: cover;
    background: var(--surface);
  }

  .pictures {
    max-width: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: calc(16 * var(--v));
  }

  .pictures .avatar {
    flex: none;
  }

  .place .car-image {
    height: calc(0.8 * var(--avatar));
    --car-image-edge: calc(4 * var(--v));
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

  .initials {
    display: grid;
    place-items: center;
    font-weight: 800;
    font-size: calc(var(--avatar) * 0.4);
  }

  .who {
    max-width: 100%;
    text-align: center;
  }

  .name {
    font-size: var(--name);
    font-weight: 800;
    line-height: 1.1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .result {
    margin-top: calc(6 * var(--v));
    font-size: calc(22 * var(--v));
  }

  .block {
    width: 100%;
    height: var(--height);
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: calc(8 * var(--v));
    padding-top: calc(18 * var(--v));
    background: var(--surface);
    border-radius: calc(20 * var(--v)) calc(20 * var(--v)) 0 0;
    border: calc(3 * var(--v)) solid var(--card-border);
    border-bottom: none;
    border-top: calc(10 * var(--v)) solid var(--lane-color);
  }

  .digit {
    font-size: var(--digit);
    font-weight: 800;
    line-height: 1;
    padding: 0 calc(16 * var(--v));
    border-radius: calc(10 * var(--v));
    color: var(--digit-fg);
    background: var(--digit-bg);
  }

  .best {
    font-size: calc(15 * var(--v));
    color: var(--muted);
    text-transform: uppercase;
  }

  .best .mono {
    font-size: calc(20 * var(--v));
    font-weight: 700;
    color: var(--fg);
    text-transform: none;
  }

  .best .mono.fastest {
    color: var(--fastest);
  }

  /* The drivers of the lanes a display chose. */
  .own .block,
  .hero.own,
  .row.own {
    background: color-mix(in srgb, var(--accent) 22%, var(--surface));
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
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .value {
    font-size: calc(36 * var(--v));
    font-weight: 700;
    white-space: nowrap;
  }

  /* List: the winner's card beside everybody. */
  .split {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: calc(32 * var(--v));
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
    font-size: calc(120 * var(--v));
    font-weight: 800;
    line-height: 1;
    letter-spacing: -0.02em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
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
    color: var(--digit-fg);
    background: var(--digit-bg);
    border-radius: calc(10 * var(--v));
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: calc(16 * var(--v));
  }

  .hero .tile {
    background: var(--bg);
  }

  .hero .value {
    font-size: calc(40 * var(--v));
  }

  .record {
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: calc(12 * var(--v));
    padding: calc(12 * var(--v)) calc(18 * var(--v));
    border-radius: calc(12 * var(--v));
    border: calc(2 * var(--v)) solid var(--gold);
    color: var(--gold);
    font-size: calc(20 * var(--v));
    font-weight: 600;
  }

  .record :global(svg) {
    width: calc(24 * var(--v));
    height: calc(24 * var(--v));
    flex: none;
  }

  .list {
    flex: 0 0 calc(560 * var(--v));
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: calc(12 * var(--v) * var(--k));
  }

  /* Room for the cars' images, so that the names keep theirs. */
  .list.pictured {
    flex-basis: calc(630 * var(--v));
  }

  .list h2 {
    margin: 0;
    font-size: calc(28 * var(--v));
    font-weight: 800;
  }

  .row {
    display: grid;
    grid-template-columns:
      calc(40 * var(--v)) calc(44 * var(--v)) minmax(0, 1fr) calc(60 * var(--v))
      calc(120 * var(--v));
    gap: calc(12 * var(--v));
    align-items: center;
    padding: calc(14 * var(--v) * var(--k)) calc(18 * var(--v));
    border-radius: calc(10 * var(--v));
    background: var(--surface);
    border: calc(2 * var(--v)) solid var(--card-border);
    font-size: calc(22 * var(--v) * var(--k));
  }

  .row.first {
    border-color: var(--lane-color);
  }

  .row.head {
    background: none;
    border-color: transparent;
    padding-block: 0;
    font-size: calc(14 * var(--v));
    font-weight: 600;
    color: var(--muted);
    text-transform: uppercase;
  }

  .right {
    text-align: right;
    white-space: nowrap;
  }

  .pos {
    font-size: 1.35em;
    font-weight: 800;
  }

  .chip {
    display: inline-grid;
    place-items: center;
    width: 1.6em;
    height: 1.6em;
    border-radius: calc(8 * var(--v));
    background: var(--lane-color);
    color: var(--on-lane);
    font-weight: 800;
    font-size: 0.9em;
  }

  .row-who {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: calc(12 * var(--v));
    min-width: 0;
  }

  .row-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .row-name {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .row-best {
    font-size: 0.68em;
    color: var(--muted);
  }

  /* Taller than wide (a phone): the parts stack. */
  @media (orientation: portrait) {
    .winner {
      --v: min(100vw / 800, 100vh / 1500);
      overflow-y: auto;
    }

    /* In reach though the list is longer than the screen. */
    .footer {
      position: sticky;
      bottom: 0;
      padding: 8px 0;
      background: var(--bg);
    }

    header {
      flex-wrap: wrap;
    }

    .split {
      flex-direction: column;
      flex: none;
    }

    .hero {
      flex: none;
    }

    .list {
      flex: none;
    }

    .row {
      font-size: calc(26 * var(--v));
    }

    .podium {
      flex: none;
      padding-top: calc(48 * var(--v));
    }

    /* No room side by side. */
    .place .pictures {
      flex-direction: column;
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
