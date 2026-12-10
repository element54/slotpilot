<script lang="ts">
  import IconButton from './IconButton.svelte';
  import type { Car, Driver, Team } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import type { Lane } from './lib/protocol';
  import {
    addDriver,
    assignmentOf,
    choiceOf,
    choose,
    crewOf,
    isTeam,
    removeDriver,
    startWith,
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
  const driverName = (id: number) => drivers.find((d) => d.id === id)?.name ?? '–';
  const idOf = (value: string) => (value === '' ? null : Number(value));
</script>

<div class="assign-row" style:--lane-color={lane.color}>
  <span class="assign-lane">{name}</span>
  <label>
    <span class="visually-hidden">{t('setup.driver')}</span>
    <select
      value={choiceOf(assignment)}
      onchange={(event) => onassign(choose(assignment, event.currentTarget.value, teams))}
    >
      <option value="">{t('setup.no_driver')}</option>
      {#if teams.length > 0}
        <optgroup label={t('teams.title')}>
          {#each teams as team (team.id)}
            <option value="team:{team.id}">{team.name}</option>
          {/each}
        </optgroup>
      {/if}
      <optgroup label={t('roster.drivers')}>
        {#each drivers as driver (driver.id)}
          <option value="driver:{driver.id}">{driver.name}</option>
        {/each}
      </optgroup>
    </select>
  </label>
  <label>
    <span class="visually-hidden">{t('setup.car')}</span>
    <select
      value={assignment.car ?? ''}
      onchange={(event) => onassign({ ...assignment, car: idOf(event.currentTarget.value) })}
    >
      <option value="">{t('setup.no_car')}</option>
      {#each cars as car (car.id)}
        <option value={car.id}>{car.name}</option>
      {/each}
    </select>
  </label>
  {#if assignment.driver !== null}
    <div class="crew">
      {#if isTeam(assignment)}
        <ol>
          {#each crew as member, index (member)}
            <li>
              <span>{driverName(member)}</span>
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
      <label>
        <span class="visually-hidden">{t('setup.add_driver')}</span>
        <select
          value=""
          onchange={(event) => {
            const id = idOf(event.currentTarget.value);
            event.currentTarget.value = '';
            if (id !== null) onassign(addDriver(assignment, id));
          }}
        >
          <option value="">{t('setup.add_driver')}</option>
          {#each drivers.filter((d) => !crew.includes(d.id)) as driver (driver.id)}
            <option value={driver.id}>{driver.name}</option>
          {/each}
        </select>
      </label>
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

  select {
    min-width: 200px;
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
