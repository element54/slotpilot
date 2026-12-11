<script lang="ts">
  // Correcting laps: split a lap the sensor missed a pass in, strike one,
  // change a lap time or add and take off laps. Race control
  // (CorrectionPanel) and saved results use it alike.
  import { CORRECTION_KINDS, correctionFromInput, type CorrectionKind } from './lib/corrections';
  import type { MessageKey, Params } from './lib/i18n';
  import type { Correction } from './lib/protocol';
  import PencilLine from '@lucide/svelte/icons/pencil-line';

  let {
    targets,
    recent = () => null,
    t,
    oncorrect,
  }: {
    /** Whose laps may be corrected, in order: an id and its name. */
    targets: readonly { id: number; label: string }[];
    /** The last laps of `target` as a text, to find the lap; `null`: none. */
    recent?: (target: number) => string | null;
    t: (key: MessageKey, params?: Params) => string;
    oncorrect: (target: number, correction: Correction) => void;
  } = $props();

  let target = $state<number | null>(null);
  let kind = $state<CorrectionKind>('split_lap');
  let lap = $state(1);
  let value = $state(1);

  $effect(() => {
    if (target === null || !targets.some((each) => each.id === target)) {
      target = targets[0]?.id ?? null;
    }
  });

  const correction = $derived(correctionFromInput(kind, lap, value));
  const laps = $derived(target === null ? null : recent(target));

  function correct(event: SubmitEvent) {
    event.preventDefault();
    if (target === null || correction === null) return;
    oncorrect(target, correction);
  }
</script>

<form class="make no-print" onsubmit={correct}>
  <label>
    <span>{t('corrections.driver')}</span>
    <select bind:value={target}>
      {#each targets as each (each.id)}
        <option value={each.id}>{each.label}</option>
      {/each}
    </select>
  </label>
  <label>
    <span>{t('corrections.kind')}</span>
    <select bind:value={kind}>
      {#each CORRECTION_KINDS as each (each)}
        <option value={each}>{t(`corrections.kind.${each}`)}</option>
      {/each}
    </select>
  </label>
  {#if kind !== 'adjust_laps'}
    <label>
      <span>{t('corrections.lap')}</span>
      <input class="number" type="number" min="1" step="1" bind:value={lap} />
    </label>
  {/if}
  {#if kind === 'set_lap_time'}
    <label>
      <span>{t('corrections.seconds')}</span>
      <input class="number" type="number" min="0.001" step="0.001" bind:value />
    </label>
  {:else if kind === 'adjust_laps'}
    <label>
      <span>{t('corrections.laps')}</span>
      <input class="number" type="number" step="1" bind:value />
    </label>
  {/if}
  <button class="primary" disabled={target === null || correction === null}>
    <PencilLine />{t('corrections.correct')}
  </button>
</form>
{#if laps !== null}
  <p class="hint no-print">{t('corrections.recent', { laps })}</p>
{/if}

<style>
  .make {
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

  label > span {
    font-size: var(--text-sm);
    color: var(--muted);
  }

  .number {
    width: 6em;
  }
</style>
