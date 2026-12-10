<script lang="ts">
  // Race control chooses the drivers of a race in heats, each with a car,
  // and how the start order is decided.
  import type { Car, Driver, Team } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import {
    addEntrant,
    availableDrivers,
    availableTeams,
    entrantName,
    entrantInputs,
    moveEntrant,
    removeEntrant,
    setCar,
    teamEntrant,
  } from './lib/meeting';
  import type { ClientMessage, EntrantInput, Meeting, StartOrder } from './lib/protocol';
  import IconButton from './IconButton.svelte';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Plus from '@lucide/svelte/icons/plus';
  import Shuffle from '@lucide/svelte/icons/shuffle';
  import X from '@lucide/svelte/icons/x';

  let {
    meeting,
    drivers,
    teams,
    cars,
    send,
    t,
  }: {
    meeting: Meeting;
    drivers: Driver[];
    teams: Team[];
    cars: Car[];
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const orders: StartOrder[] = ['random', 'manual', 'qualifying'];

  /** The chosen drivers in start order, as the service takes them. */
  const list = $derived(entrantInputs(meeting.entrants));
  const available = $derived(availableDrivers(drivers, list));
  const availableTeamList = $derived(availableTeams(teams, list));

  let newDriver = $state('');
  let newCar = $state('');

  /** A select's value as an id; empty means none. */
  const idOf = (value: string) => (value === '' ? null : Number(value));

  function update(entrants: EntrantInput[]) {
    send({ type: 'set_entrants', entrants });
  }

  function add() {
    const [kind, id] = newDriver.split(':');
    const car = idOf(newCar);
    const team = teams.find((team) => kind === 'team' && team.id === Number(id));
    const entrant = team ? teamEntrant(team, car) : id ? { driver: Number(id), car } : null;
    if (entrant === null) return;
    update(addEntrant(list, entrant));
    newDriver = '';
    newCar = '';
  }
</script>

<section class="meeting-setup">
  <h2>{t('meeting.drivers')}</h2>
  <div class="order">
    <label>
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
    {#if meeting.order === 'random'}
      <button onclick={() => send({ type: 'draw_start_order' })}>
        <Shuffle />{t('meeting.draw_again')}
      </button>
    {/if}
  </div>
  {#if meeting.order === 'qualifying'}
    <p class="hint">
      {t(meeting.qualifying_result ? 'meeting.order.qualifying_hint' : 'meeting.no_qualifying')}
    </p>
  {/if}

  <ol>
    {#each meeting.entrants as entrant, index (entrant.driver.id)}
      <li>
        <span class="position">{index + 1}</span>
        <span class="name">
          {entrantName(entrant)}
          {#if entrant.team}
            <span class="crew">{(entrant.drivers ?? []).map((d) => d.name).join(', ')}</span>
          {/if}
        </span>
        <label>
          <span class="visually-hidden">{t('setup.car')}</span>
          <select
            value={entrant.car?.id ?? ''}
            onchange={(event) =>
              update(setCar(list, entrant.driver.id, idOf(event.currentTarget.value)))}
          >
            <option value="">{t('setup.no_car')}</option>
            {#each cars as car (car.id)}
              <option value={car.id}>{car.name}</option>
            {/each}
          </select>
        </label>
        {#if meeting.order === 'manual'}
          <IconButton
            icon={ArrowUp}
            label={t('meeting.move_up')}
            disabled={index === 0}
            onclick={() => update(moveEntrant(list, index, -1))}
          />
          <IconButton
            icon={ArrowDown}
            label={t('meeting.move_down')}
            disabled={index === list.length - 1}
            onclick={() => update(moveEntrant(list, index, 1))}
          />
        {/if}
        <IconButton
          icon={X}
          label={t('meeting.remove')}
          onclick={() => update(removeEntrant(list, entrant.driver.id))}
        />
      </li>
    {/each}
  </ol>
  {#if meeting.entrants.length === 0}
    <p class="hint">{t('meeting.no_entrants')}</p>
  {/if}

  {#if available.length > 0 || availableTeamList.length > 0}
    <div class="add">
      <label>
        <span class="visually-hidden">{t('setup.driver')}</span>
        <select bind:value={newDriver}>
          <option value="">{t('setup.no_driver')}</option>
          {#if availableTeamList.length > 0}
            <optgroup label={t('teams.title')}>
              {#each availableTeamList as team (team.id)}
                <option value="team:{team.id}">{team.name}</option>
              {/each}
            </optgroup>
          {/if}
          <optgroup label={t('roster.drivers')}>
            {#each available as driver (driver.id)}
              <option value="driver:{driver.id}">{driver.name}</option>
            {/each}
          </optgroup>
        </select>
      </label>
      <label>
        <span class="visually-hidden">{t('setup.car')}</span>
        <select bind:value={newCar}>
          <option value="">{t('setup.no_car')}</option>
          {#each cars as car (car.id)}
            <option value={String(car.id)}>{car.name}</option>
          {/each}
        </select>
      </label>
      <button disabled={newDriver === ''} onclick={add}><Plus />{t('meeting.add')}</button>
    </div>
  {:else if drivers.length === 0}
    <p class="hint">{t('setup.no_drivers_yet')}</p>
  {/if}
</section>

<style>
  .crew {
    display: block;
    font-size: 0.85em;
    color: var(--muted);
  }

  .meeting-setup {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  h2 {
    margin: 0;
    font-size: 15px;
    color: var(--muted);
  }

  .order,
  .add,
  li {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .order label {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
    font-weight: 600;
  }

  ol {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .position {
    min-width: 2ch;
    text-align: right;
    font-weight: 800;
  }

  .name {
    min-width: 180px;
    font-weight: 600;
  }

  select {
    min-width: 180px;
  }

  .hint {
    margin: 0;
    color: var(--muted);
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
