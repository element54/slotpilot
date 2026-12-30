<script lang="ts">
  // Who drives next on which lane, a line per lane (lib/views/nextDrivers.ts):
  // the lane's number in its colour, the driver or team, the car where there
  // is room, and in a race where they start. In the look of the lists of
  // `ResultFrame.svelte`, on whose screens it stands.
  import DriverName from './DriverName.svelte';
  import type { Translate } from '../lib/i18n';
  import type { Lane } from '../lib/protocol';
  import type { NextSeat } from '../lib/views/nextDrivers';

  interface Props {
    seats: readonly NextSeat[];
    lanes: readonly Lane[];
    /** The height of a line, in pixels of the 1600 × 900 draft. */
    row: number;
    /** Small, with lane and name alone, this many beside each other; on a
     * screen taller than wide two. `null`: large, one below the other. */
    small?: number | null;
    t: Translate;
  }

  let { seats, lanes, row, small = null, t }: Props = $props();

  const cars = $derived(small === null && seats.some((seat) => seat.car !== null));
  const starts = $derived(small === null && seats.some((seat) => seat.start !== null));
</script>

<div
  class="seats"
  class:columns={small === null}
  class:small={small !== null}
  class:cars
  class:starts
  style:--wide-row={row}
  style:--beside={small}
>
  {#each seats as seat, index (index)}
    <div class="row" style:--lane-color={lanes[seat.lane]?.color}>
      <span class="chip">{seat.lane + 1}</span>
      <span class="name" class:free={seat.name === null}>
        {#if seat.name}<DriverName name={seat.name} />{:else}{t('evening.lane_free')}{/if}
      </span>
      {#if cars}<span class="car">{seat.car ?? ''}</span>{/if}
      {#if starts}<span class="start">{seat.start ?? ''}</span>{/if}
    </div>
  {/each}
</div>

<style>
  .seats {
    --row: var(--wide-row);
    --gap: min(10, 0.14 * var(--row));
    --pad: 16;
    --lane: calc((0.8 * var(--row) + var(--edge)) * var(--v));
    --columns: var(--lane) minmax(0, 1fr);
    gap: calc(var(--gap) * var(--v)) calc(var(--pad) * var(--v));
  }

  .cars {
    --columns: var(--lane) minmax(0, 2fr) minmax(0, 1fr);
  }

  .starts {
    --columns: var(--lane) minmax(0, 1fr) max-content;
  }

  .cars.starts {
    --columns: var(--lane) minmax(0, 2fr) minmax(0, 1fr) max-content;
  }

  .seats .row {
    box-sizing: border-box;
    height: calc((var(--row) - var(--gap)) * var(--v));
    padding: 0 calc(var(--pad) * var(--v));
    gap: calc(var(--pad) * var(--v));
    font-size: calc(0.42 * var(--row) * var(--v));
  }

  .small {
    display: grid;
    grid-template-columns: repeat(var(--beside), minmax(0, 1fr));
    --pad: 8;
  }

  .small .row {
    grid-template-columns: max-content minmax(0, 1fr);
  }

  .name {
    min-width: 0;
    font-weight: 700;
  }

  .free,
  .car {
    color: var(--muted);
    font-weight: 500;
  }

  .car {
    min-width: 0;
    font-size: 0.6em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .start {
    font-size: 0.6em;
    font-weight: 700;
    white-space: nowrap;
  }

  /* Taller than wide (a phone): the lines a little lower, as what follows
     stands below them, and the name has the car's room. */
  @media (orientation: portrait) {
    .columns {
      --row: calc(0.9 * var(--wide-row));
    }

    .small {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .cars {
      --columns: var(--lane) minmax(0, 1fr);
    }

    .cars.starts {
      --columns: var(--lane) minmax(0, 1fr) max-content;
    }

    .car {
      display: none;
    }
  }
</style>
