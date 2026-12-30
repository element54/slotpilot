<script lang="ts">
  // The block `evening`: where the race evening under way stands, as the
  // screen between its sections shows it (EveningScreen.svelte,
  // lib/blocks/evening.ts): what comes next, large, if wished, and every
  // section with its state, the next one standing out and those driven
  // muted, as a list of a block (BlockList.svelte). Without an evening it
  // says so.
  import { nextSectionText } from '../../lib/evening';
  import type { FormValues } from '../../lib/form/described';
  import { eveningSteps } from '../../lib/blocks/evening';
  import { eveningName } from '../../lib/raceDay';
  import type { ListColumn } from '../../lib/blocks/list';
  import { isOn } from '../../lib/blocks/settings';
  import type { ViewProps } from '../../lib/views/props';
  import BlockBox from './BlockBox.svelte';
  import BlockList from './BlockList.svelte';

  let {
    snapshot,
    options,
    t,
  }: Pick<ViewProps, 'snapshot' | 't'> & { options: Readonly<FormValues> } = $props();

  const evening = $derived(snapshot.evening);
  const steps = $derived(eveningSteps(evening, options, t));
  const next = $derived(isOn(options, 'next'));
  const columns: ListColumn[] = ['name', 4.5];
</script>

{#if !evening}
  <BlockBox><p class="block-note">{t('blocks.evening.none')}</p></BlockBox>
{:else}
  <BlockList {columns} lines={steps.length + (next ? 1 : 0)} name={16}>
    <div class="list-line list-heading">
      <span class="caption">{eveningName(evening, t)}</span>
    </div>
    {#if next}
      <div class="list-line">
        <span class="next">{nextSectionText(evening, t)}</span>
      </div>
    {/if}
    {#each steps as step (step.index)}
      <div class="list-line" class:done={step.status === 'done'} class:upcoming={step.next}>
        <span class="name">{step.title}</span>
        <span class="status">{t(`evening.status.${step.status}`)}</span>
      </div>
    {/each}
  </BlockList>
{/if}

<style>
  .next {
    grid-column: 1 / -1;
    min-width: 0;
    font-weight: 800;
    color: var(--gold);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .name {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .done {
    color: var(--muted);
  }

  .upcoming .name {
    font-weight: 800;
    color: var(--accent);
  }

  .status {
    font-size: 0.7em;
    color: var(--muted);
    text-align: right;
  }
</style>
