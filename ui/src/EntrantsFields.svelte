<script lang="ts">
  // A list of drivers or teams with their cars in a form, made of the
  // pieces of the one list in race control's setup. With `absent` each has
  // a tick for being there, a team's drivers one each: who was planned is
  // unticked instead of taken off the list.
  import EntrantRow from './EntrantRow.svelte';
  import FieldAdd from './FieldAdd.svelte';
  import type { SeriesKind } from './lib/api';
  import { shownName } from './lib/driverNames';
  import { changeList, crewOf, entriesOf, togglePresence } from './lib/entrantList';
  import type { Translate } from './lib/i18n';
  import { entrantName } from './lib/meeting';
  import type { ClientMessage, EntrantInput } from './lib/protocol';
  import type { RosterChoice } from './lib/rosterChoice.svelte';

  let {
    list = $bindable(),
    absent = $bindable(),
    planned = [],
    only = null,
    choice,
    empty,
    t,
  }: {
    list: EntrantInput[];
    /** The drivers not there, by id; `undefined`: the list has no ticks. */
    absent?: number[];
    /** Who stays in the list, by the driver who starts. */
    planned?: readonly number[];
    /** What a series takes; `null`: both. */
    only?: SeriesKind | null;
    choice: RosterChoice;
    /** What an empty list says. */
    empty: string;
    t: Translate;
  } = $props();

  const field = $derived(choice.roster ? entriesOf(list, choice.roster) : []);
  const send = (message: ClientMessage) => (list = changeList(list, message));

  const there = (drivers: readonly number[]) => drivers.some((id) => !absent?.includes(id));
  function tick(drivers: readonly number[], present: boolean) {
    absent = togglePresence(absent ?? [], drivers, present);
  }
  const uid = $props.id();
</script>

{#if choice.error}<p class="error" role="alert">{choice.error}</p>{/if}
{#if choice.roster}
  {@const roster = choice.roster}
  {#if field.length === 0}
    <p class="muted">{empty}</p>
  {:else}
    <div class="table-frame setup-table entrants" class:ticked={absent !== undefined}>
      <table>
        <thead class="visually-hidden">
          <tr>
            <th>{t(absent ? 'race_day.who' : 'column.position')}</th>
            <th>{t(only === 'teams' ? 'setup.team' : 'setup.driver')}</th>
            <th>{t('setup.car')}</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          {#each field as entrant, index (entrant.driver.id)}
            {@const input = list.find((each) => each.driver === entrant.driver.id)}
            {@const drivers = input ? crewOf(input) : []}
            {#snippet presence()}
              <input
                type="checkbox"
                checked={there(drivers)}
                aria-label={t('race_day.there', { name: entrantName(entrant) })}
                onchange={(event) => tick(drivers, event.currentTarget.checked)}
              />
            {/snippet}
            {#snippet crew()}
              <span class="crew">
                {#each entrant.drivers as driver (driver.id)}
                  <label class="check" for={`${uid}-${driver.id}`}>
                    <input
                      id={`${uid}-${driver.id}`}
                      type="checkbox"
                      checked={there([driver.id])}
                      onchange={(event) => tick([driver.id], event.currentTarget.checked)}
                    />
                    {shownName(driver)}
                  </label>
                {/each}
              </span>
            {/snippet}
            <EntrantRow
              {entrant}
              place={index + 1}
              {field}
              {roster}
              {send}
              lead={absent ? presence : undefined}
              crew={absent ? crew : undefined}
              fixed={planned.includes(entrant.driver.id)}
              {t}
            />
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  <FieldAdd {field} {roster} {only} enter={choice.enter} {send} {t} />
  {#if roster.drivers.length === 0}
    <p class="muted">{t('setup.no_drivers_yet')}</p>
  {/if}
{:else if !choice.error}
  <p class="muted" role="status">{t('state.loading')}</p>
{/if}

<style>
  .crew {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 14px;
    font-weight: 400;
    font-size: var(--text-sm);
  }
</style>
