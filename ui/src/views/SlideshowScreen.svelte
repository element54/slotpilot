<script lang="ts">
  // A slide of the slide show over a whole display while race control is
  // in setup and nothing is under way (`ui/src/lib/views/slideshow.ts`):
  // the records of the track, the latest races, a series' table, the
  // highlights of the statistics, a fun fact, an image of
  // race control's own or the QR codes of the guests' sign-up while it is
  // open (`SignupPoster.svelte`). In the look of the winner screen (`ResultFrame.svelte`).
  import { shownName } from '../lib/driverNames';
  import type { Snippet } from 'svelte';
  import type { RecentResult } from '../lib/api';
  import { formatSeconds, formatSpread, formatWhen } from '../lib/format';
  import type { MessageKey, Params } from '../lib/i18n';
  import { laneNumber } from '../lib/lanes';
  import type { Snapshot } from '../lib/protocol';
  import { recordDriver } from '../lib/records';
  import { resultTitle, withName } from '../lib/results';
  import { factText, twoLineLength } from '../lib/views/funFacts';
  import { highlightPeriod, SERIES_ROWS, type Slide } from '../lib/views/slideshow';
  import ResultFrame from './ResultFrame.svelte';
  import SignupPoster from '../SignupPoster.svelte';

  interface Props {
    slide: Slide;
    snapshot: Snapshot;
    language: string;
    vintage?: boolean;
    /** Where the track's logo is served; `null`: none is shown. */
    trackLogo?: string | null;
    /** Whether the display shows its logo. */
    showLogo?: boolean;
    /** Where phones reach the service, for the sign-up's link. */
    linkOrigin?: string;
    /** What stands at the bottom: race control's buttons. */
    footer?: Snippet;
    t: (key: MessageKey, params?: Params) => string;
  }

  let {
    slide,
    snapshot,
    language,
    vintage = false,
    trackLogo = null,
    showLogo = true,
    linkOrigin = window.location.origin,
    footer,
    t,
  }: Props = $props();

  /** The colour of a lane counted from 1, as the track has it now. */
  const laneColor = (lane: number | null) =>
    lane === null ? undefined : snapshot.track.lanes[lane - 1]?.color;

  const heading = $derived.by(() => {
    switch (slide.kind) {
      case 'records':
        return t('slideshow.records', { track: slide.records.track.name });
      case 'results':
        return t('slideshow.results');
      case 'series':
        return slide.series.name;
      case 'statistics':
        return t('slideshow.statistics');
      case 'fun_fact':
        return t('slideshow.fun_fact');
      case 'signup':
        return t('slideshow.signup');
      case 'image':
        return null;
    }
  });

  const runTitle = (result: RecentResult) =>
    result.mini || result.kind !== 'race'
      ? resultTitle({ ...result, heat: null }, t, result.name)
      : withName(result.name, result.race_profile.name, t);
</script>

<ResultFrame
  {heading}
  session={t('slideshow.session')}
  badge={t('status.setup')}
  {vintage}
  {trackLogo}
  {showLogo}
  trackName={snapshot.track.name}
  {footer}
>
  <div
    class="slide"
    class:picture={slide.kind === 'image'}
    class:centered={slide.kind === 'fun_fact'}
  >
    {#if slide.kind === 'records'}
      {@const fastest = slide.records.fastest}
      <div class="record big-record">
        <span class="label">{t('slideshow.track_record')}</span>
        <span class="time">{formatSeconds(fastest.time_s)}</span>
        <span class="who">
          {recordDriver(fastest, t)}
        </span>
        <span class="when">{formatWhen(fastest.started_at, language)}</span>
      </div>
      <div class="list">
        <h2>{t('slideshow.lane_records')}</h2>
        {#each slide.records.lanes as lap (lap.lane)}
          <div class="row lane-row" style:--lane-color={laneColor(lap.lane)}>
            <span class="chip">{lap.lane}</span>
            <span>{lap.lane === null ? '–' : laneNumber(t, lap.lane)}</span>
            <span class="name">{recordDriver(lap, t)}</span>
            <span class="right gold">{formatSeconds(lap.time_s)}</span>
          </div>
        {/each}
      </div>
    {:else if slide.kind === 'results'}
      <div class="cards">
        {#each slide.results as result (result.id)}
          <section class="card">
            <h2>{runTitle(result)}</h2>
            <p class="label">{formatWhen(result.started_at, language)}</p>
            <ol class="podium">
              {#each result.podium as place (place.place)}
                <li class:gold={place.place === 1}>
                  <span class="pos">{place.place}</span>
                  <span class="name">{place.name ?? t('driver.unknown')}</span>
                  <span class="right">{t('slideshow.laps', { count: place.laps })}</span>
                </li>
              {/each}
            </ol>
            {#if result.best_lap}
              <p class="fastest best">
                {t('slideshow.best_lap', {
                  name: result.best_lap.name ?? t('driver.unknown'),
                  time: formatSeconds(result.best_lap.best_lap_s),
                })}
              </p>
            {/if}
          </section>
        {/each}
      </div>
    {:else if slide.kind === 'series'}
      {@const series = slide.series}
      <div class="list series">
        <h2>
          {t('slideshow.series_rounds', { driven: series.driven, rounds: series.rounds })}
        </h2>
        {#each series.table.rows.slice(0, SERIES_ROWS) as row (row.competitor.id)}
          <div class="row series-row" class:first={row.place === 1}>
            <span class="pos">{row.place}</span>
            <span class="name">{shownName(row.competitor)}</span>
            <span class="right gold">{t('slideshow.points', { count: row.total })}</span>
          </div>
        {/each}
      </div>
    {:else if slide.kind === 'statistics'}
      {@const now = new Date()}
      <div class="tiles">
        {#each slide.highlights as highlight (highlight.kind)}
          <section class="card tile">
            <span class="label">
              {t(`slideshow.highlight.${highlight.kind}`)} ·
              {highlightPeriod(highlight.kind, now, language)}
            </span>
            <span class="who">{shownName(highlight.driver)}</span>
            <span class="value gold">
              {#if highlight.kind === 'most_consistent'}
                {t('slideshow.consistent_value', {
                  spread: formatSpread(highlight.value),
                  count: highlight.runs,
                })}
              {:else}
                {t(`slideshow.value.${highlight.kind}`, { count: highlight.value })}
              {/if}
            </span>
          </section>
        {/each}
      </div>
    {:else if slide.kind === 'fun_fact'}
      {@const fact = factText(slide.fact, t, language)}
      <div class="fact">
        <h2>{fact.title}</h2>
        <p
          class="fact-value"
          class:long={fact.value.length > 14}
          style:--line-length={twoLineLength(fact.value)}
        >
          {fact.value}
        </p>
        <p class="fact-text">{fact.text}</p>
        {#if fact.more}<p class="fact-more">{fact.more}</p>{/if}
      </div>
    {:else if slide.kind === 'signup'}
      <div class="signup">
        <p class="lead">{t('slideshow.signup_lead')}</p>
        <SignupPoster
          {t}
          key={slide.signup.key}
          base={linkOrigin}
          wifiName={slide.signup.wifi_name}
        />
      </div>
    {:else}
      <img src={slide.image.url} alt="" />
    {/if}
  </div>
</ResultFrame>

<style>
  .slide {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: calc(32 * var(--v));
    padding: calc(24 * var(--v)) calc(48 * var(--v));
    overflow: hidden;
    --k: 1;
  }

  .signup {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: calc(16 * var(--v));
    font-size: calc(30 * var(--v));
    min-height: 0;
  }

  .signup .lead {
    margin: 0;
    color: var(--fg);
  }

  .signup :global(.signup-poster) {
    --poster-code: calc(380 * var(--v));
    --poster-gap: calc(80 * var(--v));
  }

  .slide.picture {
    padding: calc(12 * var(--v));
    justify-content: center;
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  .big-record {
    margin: 0;
    flex: 1;
    flex-direction: column;
    justify-content: center;
    gap: calc(16 * var(--v));
  }

  .big-record .label {
    color: var(--gold);
  }

  .time {
    font-size: calc(120 * var(--v));
    font-weight: 800;
    font-variant-numeric: tabular-nums;
  }

  .who {
    font-size: calc(44 * var(--v));
    font-weight: 800;
    color: var(--fg);
  }

  .when {
    font-size: calc(22 * var(--v));
    color: var(--muted);
  }

  .lane-row {
    grid-template-columns:
      calc(44 * var(--v)) calc(120 * var(--v)) minmax(0, 1fr)
      calc(140 * var(--v));
  }

  .series {
    flex: 1;
  }

  .series-row {
    grid-template-columns: calc(60 * var(--v)) minmax(0, 1fr) calc(200 * var(--v));
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cards,
  .tiles {
    flex: 1;
    display: grid;
    gap: calc(24 * var(--v));
    grid-template-columns: repeat(auto-fit, minmax(calc(420 * var(--v)), 1fr));
    align-content: center;
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: calc(12 * var(--v));
    padding: calc(20 * var(--v)) calc(24 * var(--v));
    border-radius: calc(16 * var(--v));
    background: var(--surface);
    border: calc(2 * var(--v)) solid var(--card-border);
  }

  .card h2 {
    margin: 0;
    font-family: var(--font-headings);
    font-size: calc(30 * var(--v));
    font-weight: 800;
  }

  .card p {
    margin: 0;
  }

  .podium {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: calc(8 * var(--v));
    font-size: calc(26 * var(--v));
  }

  .podium li {
    display: grid;
    grid-template-columns: calc(40 * var(--v)) minmax(0, 1fr) auto;
    gap: calc(12 * var(--v));
    align-items: baseline;
  }

  .best {
    font-size: calc(20 * var(--v));
    font-weight: 600;
  }

  .tile {
    justify-content: center;
    min-height: calc(200 * var(--v));
  }

  .value {
    font-size: calc(32 * var(--v));
    font-weight: 800;
  }

  .fact {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: calc(28 * var(--v));
    text-align: center;
    overflow-wrap: anywhere;
  }

  .fact h2,
  .fact p {
    margin: 0;
    text-wrap: balance;
  }

  .fact h2 {
    font-family: var(--font-headings);
    font-size: calc(46 * var(--v));
    font-weight: 800;
    color: var(--muted);
  }

  .fact .fact-value {
    /* At most two lines: a character is about 0.62em wide. */
    --fit: calc(var(--line) * var(--v) / (0.62 * var(--line-length)));
    --line: 1504;
    font-size: min(calc(170 * var(--v)), var(--fit));
    line-height: 1.05;
    font-weight: 800;
    font-variant-numeric: tabular-nums;
    color: var(--gold);
  }

  .fact .fact-value.long {
    font-size: min(calc(124 * var(--v)), var(--fit));
  }

  .fact .fact-text {
    max-width: 28em;
    font-size: calc(52 * var(--v));
    line-height: 1.3;
    font-weight: 600;
    color: var(--fg);
  }

  .fact .fact-more {
    max-width: 38em;
    font-size: calc(36 * var(--v));
    line-height: 1.3;
    color: var(--muted);
  }

  /* Taller than wide (a phone, a display on its side): the parts stack. */
  @media (orientation: portrait) {
    .slide {
      flex-direction: column;
      flex: none;
    }

    .slide.centered {
      flex: 1 0 auto;
    }

    .fact .fact-value {
      --line: 704;
      font-size: min(calc(130 * var(--v)), var(--fit));
    }

    .fact .fact-value.long {
      font-size: min(calc(100 * var(--v)), var(--fit));
    }

    .fact .fact-text {
      font-size: calc(46 * var(--v));
    }
  }
</style>
