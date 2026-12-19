<script lang="ts">
  // The tournament bracket over a whole display: between duels in every race
  // view (in place of a heat's finish screen), always in the bracket's own
  // design. In the look of the winner screen (`ResultFrame.svelte`).
  import type { Snippet } from 'svelte';
  import BracketTree from '../BracketTree.svelte';
  import { bracketOf } from '../lib/blocks/bracket';
  import type { MessageKey, Params } from '../lib/i18n';
  import type { Snapshot } from '../lib/protocol';
  import { sessionLabel } from '../lib/session';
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
    <BracketTree {columns} display {t} />
  {:else}
    <p class="none">{t('bracket.none')}</p>
  {/if}
</ResultFrame>

<style>
  .none {
    margin: auto;
    font-size: calc(32 * var(--v));
    color: var(--muted);
  }
</style>
