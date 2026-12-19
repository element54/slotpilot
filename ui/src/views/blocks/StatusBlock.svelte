<script lang="ts">
  // The block `status`: the race's state as the badge of the TV big
  // screen's head (StateBadge.svelte), as large as its field allows, with
  // a chaos switch, the finish and the end (lib/blocks/status.ts).
  import { raceStatus } from '../../lib/blocks/status';
  import type { ViewProps } from '../../lib/views/props';
  import StateBadge from '../StateBadge.svelte';

  let { snapshot, t }: Pick<ViewProps, 'snapshot' | 't'> = $props();

  const status = $derived(raceStatus(snapshot));
</script>

<div class="status-block">
  <div class="badge"><StateBadge text={t(status.key)} tone={status.tone} /></div>
</div>

<style>
  .status-block {
    flex: 1;
    min-width: 0;
    min-height: 0;
    container-type: size;
    display: grid;
    place-items: center;
  }

  .badge {
    max-width: 100%;
    overflow: hidden;
    font-size: min(45cqh, 7cqw, calc(40 * var(--v)));
    /* The dot as the head's: two thirds of the text. */
    --dot: 0.67em;
  }
</style>
