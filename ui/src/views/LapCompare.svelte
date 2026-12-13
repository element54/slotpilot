<script lang="ts">
  // The last lap against the best before it, in the driver cockpits: the
  // difference and what it compares with. Sized by the font-size around it
  // (the hint's); the difference is twice as large.
  import { formatLapTime } from '../lib/format';
  import type { MessageKey, Params } from '../lib/i18n';
  import { formatDelta } from '../lib/views/cockpit';

  let {
    delta,
    previousBestMs,
    t,
  }: {
    /** Last lap less the best before it, in milliseconds. */
    delta: number;
    previousBestMs: number;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();
</script>

<div class="delta mono" class:faster={delta < 0} class:slower={delta > 0}>
  {formatDelta(delta)}
</div>
<div class="hint">
  {t(delta < 0 ? 'cockpit.new_best' : 'cockpit.delta_best', {
    time: formatLapTime(previousBestMs),
  })}
</div>

<style>
  .delta {
    font-size: 2em;
    font-weight: 700;
    padding: 0.1em 0.4em;
    border-radius: 0.25em;
    background: var(--bg);
  }

  .delta.slower {
    color: var(--slower);
    background: color-mix(in srgb, var(--slower) 18%, transparent);
  }

  .delta.faster {
    color: var(--personal-best);
    background: color-mix(in srgb, var(--personal-best) 18%, transparent);
  }

  .hint {
    color: var(--muted);
    line-height: 1.35;
  }
</style>
