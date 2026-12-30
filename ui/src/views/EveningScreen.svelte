<script lang="ts">
  // The plan of a race evening over a whole display between its sections
  // (in setup): what comes next, large, and every section with where it
  // stands. In the look of the winner screen (`ResultFrame.svelte`).
  import type { Snippet } from 'svelte';
  import { nextSectionText, planOf } from '../lib/evening';
  import { eveningCaption, eveningName } from '../lib/raceDay';
  import type { MessageKey, Params } from '../lib/i18n';
  import type { Snapshot } from '../lib/protocol';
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

  const evening = $derived(snapshot.evening!);
  const plan = $derived(planOf(evening, t));
</script>

<ResultFrame
  heading={eveningName(evening, t)}
  session={eveningCaption(evening, t)}
  badge={t('status.setup')}
  {vintage}
  {trackLogo}
  {showLogo}
  trackName={snapshot.track.name}
  {footer}
>
  <div class="evening">
    <p class="next">{nextSectionText(evening, t)}</p>
    <ol class="plan">
      {#each plan as step (step.index)}
        <li class:next={step.next} class:done={step.status === 'done'}>
          <span class="name">{step.title}</span>
          <span class="status">{t(`evening.status.${step.status}`)}</span>
        </li>
      {/each}
    </ol>
  </div>
</ResultFrame>

<style>
  .evening {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: calc(24 * var(--v));
    padding: calc(24 * var(--v)) calc(48 * var(--v));
    overflow: hidden;
  }

  .next {
    margin: 0;
    font-size: calc(48 * var(--v));
    font-weight: 800;
    color: var(--gold);
  }

  .plan {
    margin: 0;
    padding-left: calc(48 * var(--v));
    display: flex;
    flex-direction: column;
    gap: calc(10 * var(--v));
    font-size: calc(30 * var(--v));
  }

  .plan li {
    display: flex;
    gap: calc(24 * var(--v));
    align-items: baseline;
  }

  .plan li.done {
    color: var(--muted);
  }

  .plan li.next .name {
    font-weight: 800;
    color: var(--accent);
  }

  .status {
    font-size: 0.7em;
    color: var(--muted);
  }
</style>
