<script lang="ts">
  // The tournament bracket over a whole display: between duels in every race
  // view (in place of a heat's finish screen), always in the bracket's own
  // design. In the look of the winner screen (`ResultFrame.svelte`).
  import type { Snippet } from 'svelte';
  import BracketTree from '../BracketTree.svelte';
  import { bracketColumns, liveBracket } from '../lib/bracket';
  import type { MessageKey, Params } from '../lib/i18n';
  import { entrantName, entrantOf } from '../lib/meeting';
  import type { Snapshot } from '../lib/protocol';
  import { sessionLabel } from '../lib/session';
  import ResultFrame from './ResultFrame.svelte';

  interface Props {
    snapshot: Snapshot;
    vintage?: boolean;
    /** Where the track's logo is served; `null`: none is shown. */
    trackLogo?: string | null;
    /** What stands at the bottom: race control's buttons. */
    footer?: Snippet;
    t: (key: MessageKey, params?: Params) => string;
  }

  let { snapshot, vintage = false, trackLogo = null, footer, t }: Props = $props();

  const meeting = $derived(snapshot.meeting);
  const name = (driver: number) => {
    const entrant = meeting ? entrantOf(meeting, driver) : undefined;
    return entrant ? entrantName(entrant) : '–';
  };
  const bracket = $derived(meeting ? liveBracket(meeting, snapshot.state, name) : null);
  const columns = $derived(bracket ? bracketColumns(bracket.rounds, bracket.duels) : []);
</script>

<ResultFrame
  heading={t('meeting.round.bracket')}
  session={sessionLabel(snapshot, t)}
  badge={t(`status.${snapshot.state}`)}
  {vintage}
  {trackLogo}
  trackName={snapshot.track.name}
  {footer}
>
  {#if bracket}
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
