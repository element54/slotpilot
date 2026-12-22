<script lang="ts">
  // The start mark of a lane, the same in every race view and in the place
  // of the finish mark (the shared field `.lane-mark` in app.css): red with
  // "False start" while the lane's false start shows, else in a pursuit
  // race the time left until the lane's own green, else the driver's
  // reaction time for a few seconds after they reacted, the best of the
  // start highlighted in the colour of the fastest lap, else in setup before
  // a race that asks who is ready (the track's ready buttons) "Ready" with
  // green lamps, or a quiet "Not ready", never between heats (`laneStart` in
  // lib/startLights.ts). Each state of a lane's start is one branch here,
  // in the order they take the field. The view places it where it covers no
  // value and sets its text size (--finish-size).
  import { formatLapTime } from '../lib/format';
  import { formatGreenIn, type LaneStart } from '../lib/startLights';
  import type { ViewProps } from '../lib/views/props';

  let { start, t }: Pick<ViewProps, 't'> & { start: LaneStart } = $props();
</script>

{#if start.falseStart}
  <div class="lane-mark start-mark false-start" role="status">
    <span class="lamp red" aria-hidden="true"></span>
    <span class="text">{t('lights.lane_false_start')}</span>
    <span class="lamp red" aria-hidden="true"></span>
  </div>
{:else if start.greenInMs !== null}
  <div class="lane-mark start-mark green-in" role="timer">
    <span class="lamp yellow" aria-hidden="true"></span>
    <span class="text">{t('lights.lane_green_in')}</span>
    <span class="mono">{formatGreenIn(start.greenInMs)}</span>
    <span class="lamp yellow" aria-hidden="true"></span>
  </div>
{:else if start.reaction}
  <div class="lane-mark start-mark reaction" class:best={start.reaction.best} role="status">
    <span class="lamp green" aria-hidden="true"></span>
    <span class="text">
      {t(start.reaction.best ? 'lights.lane_best_start' : 'lights.lane_reaction')}
    </span>
    <span class="mono">{formatLapTime(start.reaction.ms)}</span>
    <span class="lamp green" aria-hidden="true"></span>
  </div>
{:else if start.ready === 'ready'}
  <div class="lane-mark start-mark ready" role="status">
    <span class="lamp green" aria-hidden="true"></span>
    <span class="text">{t('ready.ready')}</span>
    <span class="lamp green" aria-hidden="true"></span>
  </div>
{:else if start.ready === 'waiting'}
  <div class="lane-mark start-mark waiting" role="status">
    <span class="lamp" aria-hidden="true"></span>
    <span class="text">{t('ready.waiting')}</span>
    <span class="lamp" aria-hidden="true"></span>
  </div>
{/if}

<style>
  .start-mark {
    justify-content: center;
  }

  .false-start {
    background: var(--false-start);
    color: var(--button-danger-fg);
  }

  /* The countdown to the own green and the reaction in the colours of the
     finish mark (the vintage board sets its own), the best reaction in the
     colour of the fastest lap. */
  .green-in,
  .reaction {
    background: var(--finish-bg, var(--fg));
    color: var(--finish-fg, var(--bg));
  }

  .reaction.best {
    background: var(--fastest);
    color: var(--bg);
  }

  /* Ready in the colours of the finish mark; not ready yet only outlined,
     so the lanes still missing stand out without shouting. */
  .ready {
    background: var(--finish-bg, var(--fg));
    color: var(--finish-fg, var(--bg));
  }

  .waiting {
    border: 0.08em solid currentColor;
    opacity: 0.7;
  }

  /* A lit lamp in its housing on both sides, as on the start lights. */
  .lamp {
    box-sizing: border-box;
    flex: none;
    width: 1em;
    height: 1em;
    border: 0.15em solid var(--lamp-housing);
    border-radius: 50%;
  }

  .red {
    background: var(--lamp-red);
  }

  .yellow {
    background: var(--lamp-yellow);
  }

  .green {
    background: var(--lamp-green);
  }
</style>
