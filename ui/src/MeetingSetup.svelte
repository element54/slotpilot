<script lang="ts">
  // Race control's setup of a race in heats: the list of drivers, everyone
  // in it, each with a car, and how the start order is decided. The same for
  // a qualifying whose drivers take turns, whose order the plan below has
  // (HeatPlan.svelte): the lanes are drawn there. Without the
  // drivers and cars to choose from (nobody logged in, or not loaded) the
  // table only tells who takes part.
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Shuffle from '@lucide/svelte/icons/shuffle';
  import EntrantRow from './EntrantRow.svelte';
  import FieldAdd from './FieldAdd.svelte';
  import IconButton from './IconButton.svelte';
  import type { Roster } from './lib/field';
  import type { Translate } from './lib/i18n';
  import type { ClientMessage, Entrant, FieldEntry, Meeting, StartOrder } from './lib/protocol';

  let {
    meeting,
    field,
    roster,
    enter,
    send,
    t,
  }: {
    /** The race in heats; `null` in a qualifying. */
    meeting: Meeting | null;
    /** The list in race control's order; `meeting` has it in start order. */
    field: FieldEntry[];
    /** What to choose from; `null` for who may not, or until it is loaded. */
    roster: Roster | null;
    /** Makes a guest of a name typed and answers the driver's id
     * (RaceSetup.svelte). */
    enter: (name: string, taken: readonly number[]) => Promise<number | null>;
    send: (message: ClientMessage) => void;
    t: Translate;
  } = $props();

  const entrants = $derived<readonly Entrant[]>(meeting?.entrants ?? field);
  const orders: StartOrder[] = ['random', 'manual', 'qualifying'];
</script>

<section class="panel wide">
  <div class="panel-head">
    <h2>
      {t('setup.lanes')}
      <span class="muted">{entrants.length}</span>
    </h2>
    {#if !meeting}
      <!-- The order is that of the plan. -->
    {:else if roster}
      {#if meeting.order === 'random'}
        <button onclick={() => send({ type: 'draw_start_order' })}>
          <Shuffle />{t('meeting.draw_again')}
        </button>
      {/if}
      <label class="order">
        <span>{t('meeting.order')}</span>
        <select
          value={meeting.order}
          onchange={(event) =>
            send({ type: 'set_start_order', order: event.currentTarget.value as StartOrder })}
        >
          {#each orders as order (order)}
            <option value={order}>{t(`meeting.order.${order}`)}</option>
          {/each}
        </select>
      </label>
    {:else}
      <span class="muted">{t('meeting.order')}: {t(`meeting.order.${meeting.order}`)}</span>
    {/if}
  </div>
  {#if roster && meeting?.order === 'qualifying'}
    <p class="hint">
      {t(meeting.qualifying_result ? 'meeting.order.qualifying_hint' : 'meeting.no_qualifying')}
    </p>
  {/if}

  {#if entrants.length === 0}
    <p class="muted">{t('meeting.no_entrants')}</p>
  {:else}
    <div class="table-frame setup-table entrants">
      <table>
        <thead>
          <tr>
            <th><span class="visually-hidden">{t('column.position')}</span></th>
            <th>{t('setup.driver')}</th>
            <th>{t('setup.car')}</th>
            {#if roster}<th></th>{/if}
          </tr>
        </thead>
        <tbody>
          {#each entrants as entrant, index (entrant.driver.id)}
            {@const move = (to: number) =>
              send({ type: 'move_entrant', driver: entrant.driver.id, to })}
            <EntrantRow {entrant} place={index + 1} {field} {roster} {send} {t}>
              {#snippet actions()}
                {#if meeting?.order === 'manual'}
                  <IconButton
                    icon={ArrowUp}
                    label={t('meeting.move_up')}
                    disabled={index === 0}
                    onclick={() => move(index - 1)}
                  />
                  <IconButton
                    icon={ArrowDown}
                    label={t('meeting.move_down')}
                    disabled={index === entrants.length - 1}
                    onclick={() => move(index + 1)}
                  />
                {/if}
              {/snippet}
            </EntrantRow>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  {#if roster}
    <FieldAdd {field} {roster} {enter} {send} {t} />
    {#if roster.drivers.length === 0}
      <p class="muted">{t('setup.no_drivers_yet')}</p>
    {/if}
  {/if}
</section>

<style>
  .order {
    flex-direction: row;
    align-items: center;
    gap: 8px;
  }
</style>
