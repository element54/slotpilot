<script lang="ts">
  // Who the start begins with, small above race control's buttons where the
  // slide show or a race day closed covers the lanes: what is set up, and the lanes with their
  // drivers in one row or, with many, in two. As a part of the screen's
  // footer, so that the slide gives way to it; its sizes follow the window
  // alone, not the room the footer leaves (`--v` of ResultFrame.svelte).
  import { setUpText, startText } from '../lib/evening';
  import type { Translate } from '../lib/i18n';
  import type { FieldEntry, Snapshot } from '../lib/protocol';
  import { nextDrivers } from '../lib/views/nextDrivers';
  import NextSeats from './NextSeats.svelte';

  let {
    snapshot,
    field,
    closed = false,
    t,
  }: {
    snapshot: Snapshot;
    field: readonly FieldEntry[];
    /** Whether the race day is closed: then nothing is next in it. */
    closed?: boolean;
    t: Translate;
  } = $props();

  /** The most lanes beside each other. */
  const BESIDE = 4;

  const next = $derived(nextDrivers(snapshot, field, t));
  const seats = $derived(next.seats.some((seat) => seat.name !== null) ? next.seats : []);
  const beside = $derived(
    seats.length <= BESIDE ? Math.max(1, seats.length) : Math.ceil(seats.length / 2),
  );
  const title = $derived(
    [closed ? startText(snapshot, t) : setUpText(snapshot, t).next, next.title]
      .filter((part) => part !== null)
      .join(' · '),
  );
</script>

<div class="next-line">
  <p class:closed>{title}</p>
  {#if seats.length > 0}
    <NextSeats {seats} lanes={snapshot.track.lanes} row={44} small={beside} {t} />
  {/if}
</div>

<style>
  .next-line {
    --v: min(100vw / 1600, 100vh / 900);
    display: flex;
    flex-direction: column;
    gap: calc(8 * var(--v));
    margin-bottom: calc(16 * var(--v));
  }

  p {
    margin: 0;
    overflow: hidden;
    font-size: calc(24 * var(--v));
    line-height: 1.2;
    font-weight: 700;
    color: var(--gold);
    text-align: center;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* The race day next stands out, not what is still set up. */
  .closed {
    color: var(--fg);
  }

  @media (orientation: portrait) {
    .next-line {
      --v: min(100vw / 800, 100vh / 1500);
    }
  }
</style>
