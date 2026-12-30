<script lang="ts">
  // Correcting laps: split a lap the sensor missed a pass in, strike one,
  // change a lap time or add and take off laps. Saved results choose the
  // driver here; race control opens it for one driver (`single`,
  // RaceFormPanel), laid out for a narrow column.
  import { untrack } from 'svelte';
  import {
    CORRECTION_KINDS,
    MAX_LAP_ADJUSTMENT,
    correctionFromInput,
    lapAdjustmentProblem,
    type CorrectionKind,
  } from './lib/corrections';
  import type { MessageKey, Params } from './lib/i18n';
  import { limitParams } from './lib/limits';
  import type { Correction } from './lib/protocol';
  import { idEntries } from './lib/pick';
  import PickBox from './PickBox.svelte';
  import PencilLine from '@lucide/svelte/icons/pencil-line';

  let {
    targets,
    recent = () => null,
    runsOf = () => [],
    single = false,
    oncancel,
    t,
    oncorrect,
  }: {
    /** Whose laps may be corrected, in order: an id and its name. */
    targets: readonly { id: number; label: string }[];
    /** The last laps of `target` as a text, to find the lap; `null`: none. */
    recent?: (target: number) => string | null;
    /** In a saved qualifying: the runs of `target` to choose from, where
     * they drove more than once. */
    runsOf?: (target: number) => readonly { run: number; label: string }[];
    /** For the one of `targets`, whom the heading names: no choice. */
    single?: boolean;
    /** Shows a button to cancel. */
    oncancel?: () => void;
    t: (key: MessageKey, params?: Params) => string;
    oncorrect: (target: number, correction: Correction, run?: number) => void;
  } = $props();

  const id = $props.id();

  let target = $state<number | null>(untrack(() => targets[0]?.id ?? null));
  let kind = $state<CorrectionKind>('split_lap');
  let lap = $state(1);
  let value = $state(1);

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
  });

  const correction = $derived(correctionFromInput(kind, lap, value));
  /** Why the laps to add or take off are refused, while they are chosen. */
  const lapsProblem = $derived(kind === 'adjust_laps' ? lapAdjustmentProblem(value) : null);
  const laps = $derived(target === null ? null : recent(target));

  function correct(event: SubmitEvent) {
    event.preventDefault();
    if (target === null || correction === null) return;
    oncorrect(target, correction, run);
  }
</script>

<form class={single ? 'form field-grid' : 'make no-print'} onsubmit={correct}>
  {#if !single}
    <div class="combo-labelled">
      <label for="{id}-driver"><span>{t('corrections.driver')}</span></label>
      <PickBox
        id="{id}-driver"
        value={target === null ? '' : String(target)}
        entries={driverEntries}
        label={t('corrections.driver')}
        onchange={(value) => (target = Number(value))}
        {t}
      />
    </div>
  {/if}
  {#if run !== undefined}
    <label>
      <span>{t('results.run_of')}</span>
      <select bind:value={() => run, (value) => (chosenRun = value ?? null)}>
        {#each runs as each (each.run)}<option value={each.run}>{each.label}</option>{/each}
      </select>
    </label>
  {/if}
  <label class:full={single}>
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
      <input
        id="{id}-laps"
        class="number"
        type="number"
        min={-MAX_LAP_ADJUSTMENT}
        max={MAX_LAP_ADJUSTMENT}
        step="1"
        aria-invalid={lapsProblem !== null || undefined}
        aria-describedby={lapsProblem === null ? undefined : `${id}-laps-problem`}
        bind:value
      />
    </label>
  {/if}
  {#if single}
    {@render notes()}
    <div class="buttons full">
      {#if oncancel}
        <button type="button" onclick={oncancel}>{t('action.cancel')}</button>
      {/if}
      {@render submit()}
    </div>
  {:else}
    {@render submit()}
  {/if}
</form>
{#if !single}{@render notes()}{/if}

{#snippet submit()}
  <button class="primary" disabled={target === null || correction === null}>
    <PencilLine />{t('corrections.correct')}
  </button>
{/snippet}

{#snippet notes()}
  {#if lapsProblem !== null}
    <p id="{id}-laps-problem" class="error no-print full" role="alert">
      {t(lapsProblem, limitParams)}
    </p>
  {/if}
  {#if laps !== null}
    <p class="hint no-print full">{t('corrections.recent', { laps })}</p>
  {/if}
{/snippet}

<style>
  .make {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 10px;
  }

  .make label {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .combo-labelled {
    gap: 4px;
    width: 280px;
    max-width: 100%;
  }

  .make label > span {
    font-size: var(--text-sm);
    color: var(--muted);
  }

  .make .number {
    width: 6em;
  }
</style>
