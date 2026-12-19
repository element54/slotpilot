<script lang="ts">
  // The block `race-control`: race control's buttons as the race views
  // show them (ViewCommands.svelte by the frame's snippet), in the middle
  // of the field, scrolling when they do not fit. The frame gives them
  // only with a login as race control, so without one the field stays
  // empty: the layout grants no right.
  import type { RaceControl } from '../../lib/views/viewContext.svelte';

  let { commands }: { commands: RaceControl | null } = $props();
</script>

{#if commands}
  <div class="race-control-block">{@render commands()}</div>
{/if}

<style>
  .race-control-block {
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
    /* Not cut at the top when it scrolls. */
    justify-content: safe center;
  }
</style>
