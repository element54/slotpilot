<script lang="ts">
  // Race control's list of the penalties and corrections of the run on
  // show, where drivers take turns of the heat or run on show, each with a button to
  // take it back where that is allowed. They are given at the driver's row.
  import Gavel from '@lucide/svelte/icons/gavel';
  import PencilLine from '@lucide/svelte/icons/pencil-line';
  import Undo2 from '@lucide/svelte/icons/undo-2';
  import { confirmDialog } from './lib/confirm';
  import type { MessageKey, Params } from './lib/i18n';
  import { shownHeat, turnsOf } from './lib/meeting';
  import type { ClientMessage, Snapshot } from './lib/protocol';
  import { raceEntries, type RaceEntry } from './lib/raceEntries';

  let {
    snapshot,
    may,
    name,
    send,
    t,
  }: {
    snapshot: Snapshot;
    /** What is listed: what one may give. */
    may: { penalties: boolean; corrections: boolean };
    /** What the standings call row `row`: its driver, else the lane. */
    name: (row: number) => string;
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const heat = $derived(shownHeat(snapshot));
  const turns = $derived(turnsOf(snapshot));
  const entries = $derived(raceEntries(snapshot, may, name, t));

  async function revoke({ kind, revoke }: RaceEntry) {
    const question = kind === 'penalty' ? 'penalties.confirm_revoke' : 'corrections.confirm_revoke';
    if (revoke !== null && (await confirmDialog(t, t(question)))) send(revoke);
  }
</script>

<section class="panel wide entries">
  <div class="panel-head">
    <h2>
      {heat === null
        ? t('race.entries')
        : turns === 'heats'
          ? t('race.entries_heat', { heat: heat + 1 })
          : turns === 'groups'
            ? t('race.entries_group', { group: heat + 1 })
            : // One driver, whom every entry names.
              t('race.entries')}
    </h2>
  </div>
  {#if entries.length === 0}
    <p class="hint">{t('race.entries_none')}</p>
  {:else}
    <ul>
      {#each entries as entry (`${entry.kind} ${entry.id}`)}
        <li class:struck={entry.struck}>
          {#if entry.kind === 'penalty'}<Gavel />{:else}<PencilLine />{/if}
          <div>
            <strong>{entry.who}</strong> · <span class="what">{entry.what}</span>
          </div>
          <div class="muted">{entry.meta}</div>
          {#if entry.revoke}
            <button type="button" class="small" onclick={() => revoke(entry)}>
              <Undo2 />{t(entry.kind === 'penalty' ? 'penalties.revoke' : 'corrections.revoke')}
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* What was given over the whole width; below it when, by whom and where
     it stands, with the button. */
  li {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: 4px 10px;
    padding: 10px 0;
    border-top: 1px solid var(--border);
  }

  li:last-child {
    padding-bottom: 0;
  }

  li > div {
    overflow-wrap: anywhere;
  }

  li > div:first-of-type {
    grid-column: 2 / -1;
  }

  li > .muted {
    grid-column: 2;
  }

  li > :global(svg) {
    margin: 0;
  }

  .muted {
    font-size: var(--text-md);
  }

  .struck .what {
    text-decoration: line-through;
    color: var(--muted);
  }
</style>
