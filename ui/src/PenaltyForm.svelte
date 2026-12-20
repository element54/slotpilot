<script lang="ts">
  // Giving a penalty: to whom, from the race profile's catalog or entered
  // freely. Race control (PenaltyPanel) and saved results use it alike.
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
    t: (key: MessageKey, params?: Params) => string;
    ongive: (target: number, penalty: Penalty, name: string | null) => void;
  } = $props();

  const id = $props.id();

  let target = $state<number | null>(null);
  let kind = $state<PenaltyKind>('time');
  let value = $state(5);
  let reason = $state('');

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
    ongive(target, penalty, name);
  }

  function giveFree(event: SubmitEvent) {
    event.preventDefault();
    if (disabled || free === null) return;
    const name = reason.trim();
    void give(free, name === '' ? null : name);
    reason = '';
  }
</script>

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
  <form class="free" onsubmit={giveFree}>
    <select bind:value={kind} aria-label={t('penalties.kind')}>
      {#each kinds as each (each)}
        <option value={each}>{t(`penalties.kind.${each}`)}</option>
      {/each}
    </select>
    {#if kind === 'time' || kind === 'laps'}
      <label class="amount">
        <input
          type="number"
          min={kind === 'time' ? 0.1 : 1}
          max={kind === 'laps' ? MAX_PENALTY_LAPS : undefined}
          step={kind === 'time' ? 0.1 : 1}
          bind:value
        />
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
    <button class="primary" disabled={disabled || target === null || free === null}>
      <Gavel />{t('penalties.give')}
    </button>
  </form>
  {#if kind === 'stop_and_go' && stopAndGoHint}
    <p class="hint">{stopAndGoHint}</p>
  {/if}
</div>

<style>
  .give {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 10px;
  }

  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .combo-labelled {
    gap: 4px;
    width: 200px;
  }

  label > span {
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

  .amount {
    flex-direction: row;
    align-items: center;
  }

  .amount input {
    width: 5em;
  }

  .reason {
    width: 12em;
  }

  .hint {
    flex-basis: 100%;
  }
</style>
