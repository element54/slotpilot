<script lang="ts">
  // A tournament bracket for race control, always beside the heat plan: in
  // setup as it would begin, with how it is seeded and the lane it leaves
  // unused; then with the results and the next pairings.
  import HelpTip from './HelpTip.svelte';
  import BracketTree from './BracketTree.svelte';
  import { bracketColumns, liveBracket } from './lib/bracket';
  import type { MessageKey, Params } from './lib/i18n';
  import { entrantName, entrantOf } from './lib/meeting';
  import type { Meeting, RaceStatus } from './lib/protocol';

  let {
    meeting,
    state,
    boxed = false,
    t,
  }: {
    meeting: Meeting;
    state: RaceStatus;
    /** A box of its own, as in setup. */
    boxed?: boolean;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const name = (driver: number) => {
    const entrant = entrantOf(meeting, driver);
    return entrant ? entrantName(entrant) : '–';
  };
  const bracket = $derived(liveBracket(meeting, state, name));
  const columns = $derived(bracket ? bracketColumns(bracket.rounds, bracket.duels) : []);
</script>

{#if bracket}
  <section class="bracket-panel" class:panel={boxed} class:wide={boxed}>
    <h2 class:section-head={!boxed}>
      {t('meeting.round.bracket')}{#if state === 'setup'}<HelpTip
          {t}
          text={t('bracket.seeding')}
        />{/if}
    </h2>
    {#if bracket.unusedLane !== null}
      <p class="hint">
        {t(bracket.unusedLaneOff ? 'bracket.unused_lane_off' : 'bracket.unused_lane', {
          lane: bracket.unusedLane + 1,
        })}
      </p>
    {/if}
    {#if meeting.entrants.length >= 2}
      <BracketTree {columns} {t} />
    {/if}
  </section>
{/if}

<style>
  .bracket-panel {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .panel h2 {
    font-size: var(--text-xl);
  }

  .hint {
    margin: 0;
  }
</style>
