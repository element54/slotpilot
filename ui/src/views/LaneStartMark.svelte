<script lang="ts">
  // The start mark of a lane, the same in every race view and in the place
  // of the finish mark (the shared field `.lane-mark` in app.css): red with
  // "False start" while the lane's false start shows (`laneStart` in
  // lib/startLights.ts). The view places it where it covers no value and
  // sets its text size (--finish-size).
  import type { LaneStart } from '../lib/startLights';
  import type { ViewProps } from '../lib/views/props';

  let { start, t }: Pick<ViewProps, 't'> & { start: LaneStart } = $props();
</script>

{#if start.falseStart}
  <div class="lane-mark start-mark false-start" role="status">
    <span class="lamp" aria-hidden="true"></span>
    <span class="text">{t('lights.lane_false_start')}</span>
    <span class="lamp" aria-hidden="true"></span>
  </div>
{/if}

<style>
  .start-mark {
    justify-content: center;
  }

  .false-start {
    background: var(--button-danger);
    color: var(--button-danger-fg);
  }

  /* A lit red lamp in its housing on both sides, as on the start lights. */
  .lamp {
    box-sizing: border-box;
    flex: none;
    width: 1em;
    height: 1em;
    border: 0.15em solid var(--lamp-housing);
    border-radius: 50%;
    background: var(--lamp-red);
  }
</style>
