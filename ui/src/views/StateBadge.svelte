<script lang="ts">
  // The race's state as a pill (`.state-badge` in app.css) with a dot: in
  // the head of the TV big screen and as the block `status`. Green while it
  // runs, yellow while paused, a chequered dot at the finish. The size
  // follows the font size around it; the dot's is its own (`--dot`, 12
  // design pixels unless set).
  import type { StatusTone } from '../lib/blocks/status';

  let { text, tone }: { text: string; tone: StatusTone } = $props();
</script>

<div
  class="state-badge"
  class:running={tone === 'running'}
  class:paused={tone === 'paused'}
  class:finish={tone === 'finish'}
>
  <span class="dot"></span>{text}
</div>

<style>
  .dot {
    width: var(--dot, calc(12 * var(--v)));
    height: var(--dot, calc(12 * var(--v)));
    border-radius: 50%;
    background: currentColor;
  }

  .running .dot {
    background: var(--running-dot);
  }

  .finish .dot {
    background: repeating-conic-gradient(currentColor 0 25%, transparent 0 50%) 0 0 / 50% 50%;
  }
</style>
