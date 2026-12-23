<script lang="ts">
  // Race control chooses the drivers of a race in heats, each with a car,
  // and how the start order is decided. Without the drivers and cars to
  // choose from (nobody logged in, or not loaded) the table only tells who
  // takes part.
  import { shownName, withPickNames } from './lib/driverNames';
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
  import { driverEntries, typedGuest } from './lib/guests';
  import IconButton from './IconButton.svelte';
  import PickBox from './PickBox.svelte';
  import { idEntries } from './lib/pick';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Plus from '@lucide/svelte/icons/plus';
  import Shuffle from '@lucide/svelte/icons/shuffle';
  import X from '@lucide/svelte/icons/x';

  let {
    meeting,
    roster,
    enter,
    send,
    t,
  }: {
    meeting: Meeting;
    /** What to choose from; `null` for who may not, or until it is loaded. */
    roster: { drivers: Driver[]; teams: Team[]; cars: Car[] } | null;
    /** Makes a guest of a name typed and answers the driver's id
     * (RaceSetup.svelte). */
    enter: (name: string, taken: readonly number[]) => Promise<number | null>;
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const drivers = $derived(withPickNames(roster?.drivers ?? []));
  const teams = $derived(roster?.teams ?? []);
  const cars = $derived(roster?.cars ?? []);

  const orders: StartOrder[] = ['random', 'manual', 'qualifying'];

  /** The chosen drivers in start order, as the service takes them. */
  const list = $derived(entrantInputs(meeting.entrants));
  const available = $derived(availableDrivers(drivers, list));
  const availableTeamList = $derived(availableTeams(teams, list));
  /** Whoever may choose may always enter a guest. */
  const addable = $derived(roster !== null);

  const carEntries = $derived([{ value: '', text: t('setup.no_car') }, ...idEntries(cars)]);
  const newEntries = $derived([
    { value: '', text: t('setup.no_driver') },
    ...idEntries(availableTeamList, { prefix: 'team:', group: t('teams.title') }),
    ...driverEntries(available, t, 'driver:'),
  ]);

  /** Everyone in the race, a team's drivers too. */
  const taken = $derived(
    list.flatMap((entrant) => [entrant.driver, ...(entrant.co_drivers ?? [])]),
  );
  const guest = {
    label: (text: string) => {
      const name = typedGuest(text, roster?.drivers ?? [], drivers);
      return name === null ? null : t('guest.enter', { name });
    },
    run: async (text: string) => {
      const driver = await enter(text, taken);
      return driver === null ? null : `driver:${driver}`;
    },
  };
  const isGuest = (id: number) => drivers.some((driver) => driver.id === id && driver.guest);

  let newDriver = $state('');
  let newCar = $state('');

  /** A pick box's value as an id; empty means none. */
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

<section class="panel wide">
  <div class="panel-head">
    <h2>
      {t('meeting.drivers')}
      <span class="muted">{meeting.entrants.length}</span>
    </h2>
    {#if roster}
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
  {#if roster && meeting.order === 'qualifying'}
    <p class="hint">
      {t(meeting.qualifying_result ? 'meeting.order.qualifying_hint' : 'meeting.no_qualifying')}
    </p>
  {/if}

  {#if meeting.entrants.length === 0}
    <p class="muted">{t('meeting.no_entrants')}</p>
  {/if}
  {#if meeting.entrants.length > 0 || addable}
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
          {#each meeting.entrants as entrant, index (entrant.driver.id)}
            <tr>
              <td class="lead">{index + 1}</td>
              <td class="who name">
                {entrantName(entrant)}
                {#if !entrant.team && isGuest(entrant.driver.id)}
                  <span class="tag">{t('guest.mark')}</span>
                {/if}
                {#if entrant.team}
                  <span class="cell-detail">
                    {(entrant.drivers ?? []).map(shownName).join(', ')}
                  </span>
                {/if}
              </td>
              <td class="car">
                {#if roster}
                  <PickBox
                    value={entrant.car ? String(entrant.car.id) : ''}
                    entries={carEntries}
                    label={`${entrantName(entrant)}: ${t('setup.car')}`}
                    onchange={(value) => update(setCar(list, entrant.driver.id, idOf(value)))}
                    {t}
                  />
                {:else if entrant.car}
                  {entrant.car.name}
                {:else}
                  <span class="muted">{t('setup.no_car')}</span>
                {/if}
              </td>
              {#if roster}
                <td class="act">
                  <div class="row-actions nowrap">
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
                  </div>
                </td>
              {/if}
            </tr>
          {/each}
          {#if addable}
            <tr class="new">
              <td class="lead"></td>
              <td class="who">
                <PickBox
                  bind:value={newDriver}
                  entries={newEntries}
                  label={t('setup.driver')}
                  create={guest}
                  {t}
                />
              </td>
              <td class="car">
                <PickBox bind:value={newCar} entries={carEntries} label={t('setup.car')} {t} />
              </td>
              <td class="act">
                <button disabled={newDriver === ''} onclick={add}>
                  <Plus />{t('meeting.add')}
                </button>
              </td>
            </tr>
          {/if}
        </tbody>
      </table>
    </div>
  {/if}
  {#if roster?.drivers.length === 0}
    <p class="muted">{t('setup.no_drivers_yet')}</p>
  {/if}
</section>

<style>
  .order {
    flex-direction: row;
    align-items: center;
    gap: 8px;
  }

  .name {
    font-weight: 600;
  }

  .name .cell-detail {
    font-weight: 400;
  }
</style>
