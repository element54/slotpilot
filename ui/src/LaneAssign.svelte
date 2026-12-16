<script lang="ts">
  import IconButton from './IconButton.svelte';
  import PickBox from './PickBox.svelte';
  import type { Car, Driver, Team } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { idEntries } from './lib/pick';
  import type { Lane } from './lib/protocol';
  import {
    addDriver,
    assignmentOf,
    choiceOf,
    choose,
    crewOf,
    driverName,
    isTeam,
    removeDriver,
    startWith,
    withPreferredCar,
    type Assignment,
  } from './lib/teams';
  import Play from '@lucide/svelte/icons/play';
  import X from '@lucide/svelte/icons/x';

  interface Props {
    lane: Lane;
    /** The lane's name, as race control shows it. */
    name: string;
    drivers: Driver[];
    teams: Team[];
    cars: Car[];
    /** Sends the lane's new assignment. */
    onassign: (assignment: Assignment) => void;
    t: (key: MessageKey, params?: Params) => string;
  }

  let { lane, name, drivers, teams, cars, onassign, t }: Props = $props();

  const assignment = $derived(assignmentOf(lane));
  const crew = $derived(crewOf(assignment));
  const idOf = (value: string) => (value === '' ? null : Number(value));

  const whoEntries = $derived([
    { value: '', text: t('setup.no_driver') },
    ...idEntries(teams, { prefix: 'team:', group: t('teams.title') }),
    ...idEntries(drivers, { prefix: 'driver:', group: t('roster.drivers') }),
  ]);
  const carEntries = $derived([{ value: '', text: t('setup.no_car') }, ...idEntries(cars)]);
  const addEntries = $derived(idEntries(drivers.filter((d) => !crew.includes(d.id))));
</script>

<div class="assign-row" style:--lane-color={lane.color}>
  <span class="assign-lane">{name}</span>
  <PickBox
    value={choiceOf(assignment)}
    entries={whoEntries}
    label={`${name}: ${t('setup.driver')}`}
    onchange={(value) =>
      onassign(withPreferredCar(choose(assignment, value, teams), drivers, cars))}
    {t}
  />
  <PickBox
    value={assignment.car === null ? '' : String(assignment.car)}
    entries={carEntries}
    label={`${name}: ${t('setup.car')}`}
    onchange={(value) => onassign({ ...assignment, car: idOf(value) })}
    {t}
  />
  {#if assignment.driver !== null}
    <div class="crew">
      {#if isTeam(assignment)}
        <ol>
          {#each crew as member, index (member)}
            <li>
              <span>{driverName(drivers, member)}</span>
              {#if index === 0}
                <span class="starts">{t('setup.starts')}</span>
              {:else}
                <IconButton
                  icon={Play}
                  label={t('setup.start_with')}
                  onclick={() => onassign(startWith(assignment, member))}
                />
              {/if}
              <IconButton
                icon={X}
                label={t('setup.remove_driver')}
                onclick={() => onassign(removeDriver(assignment, member))}
              />
            </li>
          {/each}
        </ol>
      {/if}
      <PickBox
        value=""
        entries={addEntries}
        label={`${name}: ${t('setup.add_driver')}`}
        placeholder={t('setup.add_driver')}
        resets
        onchange={(value) => {
          const id = idOf(value);
          if (id !== null) onassign(addDriver(assignment, id));
        }}
        {t}
      />
    </div>
  {/if}
</div>

<style>
  .assign-row {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
    padding-left: 12px;
    border-left: 8px solid var(--lane-color);
  }

  .assign-lane {
    min-width: 90px;
    font-weight: 600;
  }

  .assign-row :global(.combo) {
    width: 200px;
  }

  .crew {
    flex-basis: 100%;
    padding-left: 102px;
    box-sizing: border-box;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .crew ol {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    margin: 0;
    padding-left: 1.5em;
  }

  .crew li {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .starts {
    font-size: 0.85em;
    color: var(--muted);
  }
</style>
