<script lang="ts">
  // The block `ghost`: the ghost bar of the driver views (GhostBar.svelte)
  // for each lane the display shows, in lane order, beside the lane's
  // colour and its driver, as large as the lines fit the field. Without
  // the ghost on the display, or outside practice and qualifying, it says
  // so (lib/blocks/ghost.ts).
  import { ghostNote } from '../../lib/blocks/ghost';
  import { laneViewName } from '../../lib/views/names';
  import type { ViewProps } from '../../lib/views/props';
  import DriverName from '../DriverName.svelte';
  import GhostBar from '../GhostBar.svelte';
  import BlockBox from './BlockBox.svelte';

  let {
    snapshot,
    lanes,
    ghost = null,
    t,
  }: Pick<ViewProps, 'snapshot' | 'lanes' | 'ghost' | 't'> = $props();

  const note = $derived(ghostNote(snapshot.kind, ghost));
  const shown = $derived([...lanes].sort((a, b) => a - b));
</script>

<BlockBox top>
  {#if note !== null || ghost === null}
    <p class="block-note">{t(note ?? 'blocks.ghost.off')}</p>
  {:else}
    <div class="ghosts" style:--count={Math.max(1, shown.length)}>
      {#each shown as lane (lane)}
        <div class="ghost-line">
          <span class="lane" style:background={snapshot.track.lanes[lane]?.color}></span>
          <span class="name">
            <DriverName name={laneViewName(snapshot, lane, t)} lines={1} />
          </span>
          <div class="bar"><GhostBar {snapshot} {lane} {ghost} {t} /></div>
        </div>
      {/each}
    </div>
  {/if}
</BlockBox>

<style>
  .ghosts {
    /* As large as the lines fit the field: 3.4 em each, 30 em wide. */
    font-size: min(calc(100cqh / var(--count) / 3.4), calc(100cqw / 30), calc(24 * var(--v)));
    display: flex;
    flex-direction: column;
    gap: 0.6em;
  }

  .ghost-line {
    display: grid;
    grid-template-columns: 0.35em minmax(0, 8em) minmax(0, 1fr);
    gap: 0.6em;
    align-items: center;
    height: 2.8em;
  }

  .lane {
    height: 100%;
    border-radius: 0.1em;
  }

  .name {
    min-width: 0;
    font-weight: 700;
    font-size: 1.2em;
  }

  .bar {
    min-width: 0;
  }
</style>
