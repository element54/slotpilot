<script lang="ts">
  // Giving a penalty: to whom, from the race profile's catalog or entered
  // freely. Saved results choose the driver here; race control opens it for
  // one driver (`single`, RaceFormPanel), laid out for a narrow column.
  import { untrack } from 'svelte';
  import { confirmDialog } from './lib/confirm';
  import type { MessageKey, Params } from './lib/i18n';
  import {
    MAX_PENALTY_LAPS,
    MAX_PENALTY_NAME_CHARS,
    penaltyFromInput,
    penaltyText,
    replacementMs,
    type PenaltyKind,
  } from './lib/penalties';
  import type { Penalty } from './lib/protocol';
  import { idEntries } from './lib/pick';
  import PickBox from './PickBox.svelte';
  import Gavel from '@lucide/svelte/icons/gavel';

  let {
    targets,
    kinds,
    catalog,
    replacement = $bindable(),
    stopAndGoHint = null,
    disabled = false,
    runsOf = () => [],
    single = false,
    oncancel,
    t,
    ongive,
  }: {
    /** Who may get one, in order: an id and its name. */
    targets: readonly { id: number; label: string }[];
    kinds: readonly PenaltyKind[];
    /** The race profile's named penalties of the kinds allowed. */
    catalog: readonly { name: string; penalty: Penalty }[];
    /** For a saved result: the seconds a stop-and-go adds at once, as it
     * can no longer be served; `undefined` during a run. */
    replacement?: number;
    /** How a stop-and-go is served, shown when it is chosen. */
    stopAndGoHint?: string | null;
    /** No penalty is given yet (e.g. while the catalog is loaded). */
    disabled?: boolean;
    /** In a saved qualifying: the runs of `target` to choose from, where
     * they drove more than once. */
    runsOf?: (target: number) => readonly { run: number; label: string }[];
    /** For the one of `targets`, whom the heading names: no choice. */
    single?: boolean;
    /** Shows a button to cancel. */
    oncancel?: () => void;
    t: (key: MessageKey, params?: Params) => string;
    ongive: (target: number, penalty: Penalty, name: string | null, run?: number) => void;
  } = $props();

  const id = $props.id();

  let target = $state<number | null>(untrack(() => targets[0]?.id ?? null));
  let kind = $state<PenaltyKind>(untrack(() => kinds[0] ?? 'disqualified'));
  let value = $state(5);
  let reason = $state('');

  const runs = $derived(target === null ? [] : runsOf(target));
  let chosenRun = $state<number | null>(null);
  /** The run it is for; `undefined` where there is nothing to choose. */
  const run = $derived(
    runs.some((each) => each.run === chosenRun) ? chosenRun! : runs[runs.length - 1]?.run,
  );

  const driverEntries = $derived(
    idEntries(targets.map((each) => ({ id: each.id, name: each.label }))),
  );

  $effect(() => {
    if (target === null || !targets.some((each) => each.id === target)) {
      target = targets[0]?.id ?? null;
    }
    if (!kinds.includes(kind)) kind = kinds[0] ?? 'disqualified';
  });

  /** A stop-and-go needs a replacement above 0 in a saved result. */
  const replacementOk = $derived(replacement === undefined || replacementMs(replacement) !== null);
  const givable = (penalty: Penalty) => penalty.kind !== 'stop_and_go' || replacementOk;
  const free = $derived.by(() => {
    const penalty = penaltyFromInput(kind, value);
    return penalty !== null && givable(penalty) ? penalty : null;
  });
  const allowed = $derived(catalog.filter((named) => kinds.includes(named.penalty.kind)));

  async function give(penalty: Penalty, name: string | null) {
    if (target === null) return;
    const who = targets.find((each) => each.id === target)?.label ?? '';
    if (
      penalty.kind === 'disqualified' &&
      !(await confirmDialog(t, t('penalties.confirm_disqualify', { name: who }), { danger: true }))
    )
      return;
    ongive(target, penalty, name, run);
  }

  function giveFree(event: SubmitEvent) {
    event.preventDefault();
    if (disabled || free === null) return;
    const name = reason.trim();
    void give(free, name === '' ? null : name);
    reason = '';
  }
</script>

{#snippet choices()}
  {#each kinds as each (each)}
    <option value={each}>{t(`penalties.kind.${each}`)}</option>
  {/each}
{/snippet}

{#snippet amount()}
  <input
    type="number"
    min={kind === 'time' ? 0.1 : 1}
    max={kind === 'laps' ? MAX_PENALTY_LAPS : undefined}
    step={kind === 'time' ? 0.1 : 1}
    bind:value
  />
{/snippet}

{#snippet named()}
  {#if allowed.length > 0}
    <div class="catalog" role="group" aria-label={t('penalties.catalog')}>
      {#each allowed as named, index (index)}
        <button
          type="button"
          disabled={disabled || target === null || !givable(named.penalty)}
          title={penaltyText(named.penalty, t)}
          onclick={() => give(named.penalty, named.name)}
        >
          {named.name}
        </button>
      {/each}
    </div>
  {/if}
{/snippet}

{#snippet submit()}
  <button class="primary" disabled={disabled || target === null || free === null}>
    <Gavel />{t('penalties.give')}
  </button>
{/snippet}

{#if single}
  {@render named()}
  <form class="form field-grid" onsubmit={giveFree}>
    <label class:full={kind !== 'time' && kind !== 'laps'}>
      <span>{t('penalties.kind')}</span>
      <select bind:value={kind}>{@render choices()}</select>
    </label>
    {#if kind === 'time' || kind === 'laps'}
      <label>
        <span>{t(kind === 'time' ? 'penalties.seconds' : 'penalties.unit_laps')}</span>
        {@render amount()}
      </label>
    {/if}
    {#if kind === 'stop_and_go' && stopAndGoHint}
      <p class="hint full">{stopAndGoHint}</p>
    {/if}
    <label class="full">
      <span>{t('penalties.reason')}</span>
      <input type="text" maxlength={MAX_PENALTY_NAME_CHARS} bind:value={reason} />
    </label>
    <div class="buttons full">
      {#if oncancel}
        <button type="button" onclick={oncancel}>{t('action.cancel')}</button>
      {/if}
      {@render submit()}
    </div>
  </form>
{:else}
  <div class="give no-print">
    <div class="combo-labelled">
      <label for="{id}-driver"><span>{t('penalties.driver')}</span></label>
      <PickBox
        id="{id}-driver"
        value={target === null ? '' : String(target)}
        entries={driverEntries}
        label={t('penalties.driver')}
        onchange={(value) => (target = Number(value))}
        {t}
      />
    </div>
    {#if run !== undefined}
      <label>
        <span>{t('results.run_of')}</span>
        <select bind:value={() => run, (value) => (chosenRun = value ?? null)}>
          {#each runs as each (each.run)}<option value={each.run}>{each.label}</option>{/each}
        </select>
      </label>
    {/if}
    {@render named()}
    <form class="free" onsubmit={giveFree}>
      <select bind:value={kind} aria-label={t('penalties.kind')}>{@render choices()}</select>
      {#if kind === 'time' || kind === 'laps'}
        <label class="amount">
          {@render amount()}
          <span>{kind === 'time' ? t('penalties.unit_seconds') : t('penalties.unit_laps')}</span>
        </label>
      {:else if kind === 'stop_and_go' && replacement !== undefined}
        <label class="amount">
          <span>{t('results.penalty_replacement')}</span>
          <input
            type="number"
            min="0.1"
            step="0.1"
            aria-invalid={!replacementOk}
            bind:value={replacement}
          />
          <span>{t('penalties.unit_seconds')}</span>
        </label>
      {/if}
      <input
        class="reason"
        type="text"
        maxlength={MAX_PENALTY_NAME_CHARS}
        placeholder={t('penalties.reason')}
        bind:value={reason}
      />
      {@render submit()}
    </form>
    {#if kind === 'stop_and_go' && stopAndGoHint}
      <p class="hint">{stopAndGoHint}</p>
    {/if}
  </div>
{/if}

<style>
  .give {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 10px;
  }

  .give label {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .combo-labelled {
    gap: 4px;
    width: 280px;
    max-width: 100%;
  }

  .give label > span {
    font-size: var(--text-sm);
    color: var(--muted);
  }

  .catalog,
  .free {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .give .amount {
    flex-direction: row;
    align-items: center;
  }

  .amount input {
    width: 5em;
  }

  .reason {
    width: 12em;
  }

  .give .hint {
    flex-basis: 100%;
  }
</style>
