<script lang="ts">
  // The block `heat-plan`: the heats of a race in heats, or the groups or
  // drivers of a qualifying by turns, a line each, as
  // race control's heat plan has them (lib/blocks/heatPlan.ts): the heat's
  // title, where it stands and its drivers, each beside their lane's
  // colour, as a list of a block (BlockList.svelte). The heat under way or
  // next stands out, those driven are faded. Where nobody takes turns it
  // says so.
  import type { FormValues } from '../../lib/form/described';
  import { plannedHeats, seatColumns } from '../../lib/blocks/heatPlan';
  import { heatsOf, planTitle, turnsOf } from '../../lib/meeting';
  import type { ListColumn } from '../../lib/blocks/list';
  import type { ViewProps } from '../../lib/views/props';
  import BlockBox from './BlockBox.svelte';
  import BlockList from './BlockList.svelte';

  let {
    snapshot,
    options,
    t,
  }: Pick<ViewProps, 'snapshot' | 't'> & { options: Readonly<FormValues> } = $props();

  const plan = $derived(heatsOf(snapshot));
  const heats = $derived(plannedHeats(plan, snapshot.state, options));
  const seats = $derived(seatColumns(heats));
  const columns = $derived<ListColumn[]>([
    5.5,
    4.5,
    ...Array.from({ length: seats }, () => 'name' as const),
  ]);
</script>

{#if heats.length === 0}
  <BlockBox>
    <p class="block-note">
      {t(plan ? 'meeting.no_entrants' : 'blocks.heat_plan.none')}
    </p>
  </BlockBox>
{:else}
  <BlockList {columns} lines={heats.length}>
    <div class="list-line list-heading">
      <span class="caption">{t(planTitle(turnsOf(snapshot)))}</span>
    </div>
    {#each heats as heat (heat.index)}
      <div
        class="list-line"
        class:dim={heat.status === 'driven'}
        class:current={heat.status === 'driving' || heat.status === 'next'}
      >
        <span class="title">{t(heat.title.key, heat.title.params)}</span>
        <span class="status">
          {heat.status === 'planned' ? '' : t(`meeting.status.${heat.status}`)}
        </span>
        {#each heat.seats as seat (seat.lane)}
          <span class="seat" style:--lane-color={snapshot.track.lanes[seat.lane]?.color}>
            {seat.name}
          </span>
        {/each}
      </div>
    {/each}
  </BlockList>
{/if}

<style>
  .title {
    font-weight: 700;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .status {
    font-size: 0.7em;
    color: var(--muted);
    white-space: nowrap;
  }

  .current .title {
    color: var(--accent);
  }

  .current .status {
    color: var(--fg);
    font-weight: 700;
  }

  /* A driver beside the lane's colour, as in race control's heat plan. */
  .seat {
    min-width: 0;
    padding-left: 0.3em;
    border-left: 0.3em solid var(--lane-color);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
