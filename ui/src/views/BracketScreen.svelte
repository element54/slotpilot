<script lang="ts">
  // The tournament bracket over a whole display: between duels in every race
  // view (in place of a heat's finish screen), always in the bracket's own
  // design; below it the lanes of the duel next. In the look of the winner screen (`ResultFrame.svelte`).
  import type { Snippet } from 'svelte';
  import BracketTree from '../BracketTree.svelte';
  import { bracketOf } from '../lib/blocks/bracket';
  import type { MessageKey, Params } from '../lib/i18n';
  import type { Snapshot } from '../lib/protocol';
  import { sessionLabel } from '../lib/session';
  import { nextDrivers } from '../lib/views/nextDrivers';
  import NextSeats from './NextSeats.svelte';
  import ResultFrame from './ResultFrame.svelte';

  interface Props {
    snapshot: Snapshot;
    vintage?: boolean;
    /** Where the track's logo is served; `null`: none is shown. */
    trackLogo?: string | null;
    /** Whether the display shows its logo. */
    showLogo?: boolean;
    /** What stands at the bottom: race control's buttons. */
    footer?: Snippet;
    t: (key: MessageKey, params?: Params) => string;
  }

  let { snapshot, vintage = false, trackLogo = null, showLogo = true, footer, t }: Props = $props();

  const columns = $derived(bracketOf(snapshot));
  /** Who drives on which lane at the start that comes next. */
  const waits = $derived(snapshot.state === 'setup' || snapshot.state === 'between_runs');
  const next = $derived(
    snapshot.meeting?.bracket && snapshot.kind === 'race' && waits
      ? nextDrivers(snapshot, [], t)
      : null,
  );
</script>

<ResultFrame
  heading={t('meeting.round.bracket')}
  session={sessionLabel(snapshot, t)}
  badge={t(`status.${snapshot.state}`)}
  {vintage}
  {trackLogo}
  {showLogo}
  trackName={snapshot.track.name}
  {footer}
>
  {#if columns}
    <BracketTree {columns} display scrolls {t} />
    {#if next && next.seats.length > 0}
      <section class="next">
        <h2>{t('meeting.next', { heat: next.title ?? '' })}</h2>
        <NextSeats
          seats={next.seats}
          lanes={snapshot.track.lanes}
          row={52}
          small={next.seats.length}
          {t}
        />
      </section>
    {/if}
  {:else}
    <p class="none">{t('bracket.none')}</p>
  {/if}
</ResultFrame>

<style>
  /* One line, as the bracket needs the height. */
  .next {
    flex: none;
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    align-items: center;
    gap: calc(8 * var(--v)) calc(24 * var(--v));
  }

  h2 {
    margin: 0;
    font-family: var(--font-headings);
    font-size: calc(24 * var(--v));
    font-weight: 800;
  }

  @media (orientation: portrait) {
    .next {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .none {
    margin: auto;
    font-size: calc(32 * var(--v));
    color: var(--muted);
  }
</style>
