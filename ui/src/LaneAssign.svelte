<script lang="ts">
  // A lane's row in race control's setup (LaneSetup.svelte): its driver or
  // team and its car, to choose with a `roster`, else only to read; the
  // drivers of a team lane below, and a button that brings the field to add
  // one.
  import { shownName, shownTeam, withPickNames } from './lib/driverNames';
  import { tick } from 'svelte';
  import Avatar from './Avatar.svelte';
  import FuelBar from './FuelBar.svelte';
  import IconButton from './IconButton.svelte';
  import PickBox from './PickBox.svelte';
  import ReadyToggle from './ReadyToggle.svelte';
  import { pickOnLane, WAITING, waitingOf, type Roster } from './lib/field';
  import type { MessageKey, Params } from './lib/i18n';
  import { driverEntries, typedGuest } from './lib/guests';
  import { crewNames, type LaneRow } from './lib/laneRows';
  import { idEntries } from './lib/pick';
  import { availableDrivers, entrantInputs, entrantName } from './lib/meeting';
  import type { ClientMessage, FieldEntry } from './lib/protocol';
  import { qualifyingBestText, startGapText } from './lib/pursuit';
  import {
    addDriver,
    assignmentOf,
    choiceOf,
    crewOf,
    driverName,
    isTeam,
    removeDriver,
    startWith,
    type Assignment,
  } from './lib/teams';
  import ArrowDownToLine from '@lucide/svelte/icons/arrow-down-to-line';
  import Play from '@lucide/svelte/icons/play';
  import UserPlus from '@lucide/svelte/icons/user-plus';
  import X from '@lucide/svelte/icons/x';

  interface Props {
    row: LaneRow;
    /** The list of drivers, with and without a lane. */
    field: FieldEntry[];
    /** What to choose from; `null` only shows who drives. */
    roster: Roster | null;
    /** The columns the table has. */
    withGaps: boolean;
    withReady: boolean;
    /** Race control may mark the lane ready or not ready. */
    canMark: boolean;
    /** Makes a guest of a name typed (or takes the driver of the name race
     * control says it is) and answers the driver's id; `taken` are those
     * who cannot be picked. */
    enter: (name: string, taken: readonly number[]) => Promise<number | null>;
    /** A practice is under way: a button takes the driver off the lane, and
     * teams stay as they are. */
    driving?: boolean;
    /** Puts an entry of the list on a lane or off it (LaneSetup.svelte). */
    onplace?: (entrant: FieldEntry, lane: number | null) => void;
    /** Changes when a choice sent may not have been taken. */
    resync: unknown;
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
  }

  let {
    row,
    field,
    roster,
    withGaps,
    withReady,
    canMark,
    enter,
    driving = false,
    onplace,
    resync,
    send,
    t,
  }: Props = $props();

  const id = $props.id();
  const drivers = $derived(withPickNames(roster?.drivers ?? []));
  const teams = $derived(roster?.teams ?? []);
  const cars = $derived(roster?.cars ?? []);
  const name = $derived(row.name);
  const lane = $derived(row.entry);
  const assignment = $derived(assignmentOf(lane));
  const crew = $derived(crewOf(assignment));
  const idOf = (value: string) => (value === '' ? null : Number(value));

  /** The entry of the list that has the lane. */
  const onLane = $derived(field.find((entrant) => entrant.lane === row.lane));

  /** Those who wait for a lane are offered first, and only once. */
  const waiting = $derived(waitingOf(field));
  const whoEntries = $derived([
    { value: '', text: t('setup.no_driver') },
    ...waiting.map((entrant) => ({
      value: `${WAITING}${entrant.driver.id}`,
      text: entrantName(entrant),
      group: t('field.waiting'),
    })),
    ...idEntries(
      teams.filter((team) => !waiting.some((entrant) => entrant.team?.id === team.id)),
      { prefix: 'team:', group: t('teams.title') },
    ),
    ...driverEntries(availableDrivers(drivers, entrantInputs(waiting)), t, 'driver:'),
  ]);
  const carEntries = $derived([{ value: '', text: t('setup.no_car') }, ...idEntries(cars)]);
  const addEntries = $derived(
    driverEntries(
      drivers.filter((d) => !crew.includes(d.id)),
      t,
    ),
  );

  /** What a pick box offers for a name it does not have. */
  const guest = (prefix: string, taken: () => readonly number[]) => ({
    label: (text: string) => {
      const name = typedGuest(text, roster?.drivers ?? [], drivers);
      return name === null ? null : t('guest.enter', { name });
    },
    run: async (text: string) => {
      const driver = await enter(text, taken());
      return driver === null ? null : `${prefix}${driver}`;
    },
  });

  function assign(next: Assignment) {
    send({ type: 'assign_lane', lane: row.lane, ...next });
  }

  function pick(value: string) {
    if (roster) send(pickOnLane(row.lane, assignment, value, field, roster));
  }

  /** Whether the field that adds a driver shows. */
  let adding = $state(false);
  let teamButton = $state<HTMLButtonElement | null>(null);

  async function toggleAdding() {
    adding = !adding;
    if (!adding) return;
    await tick();
    document.getElementById(`${id}-add`)?.focus();
  }

  function add(value: string) {
    const driver = idOf(value);
    if (driver === null) return;
    assign(addDriver(assignment, driver));
    adding = false;
    teamButton?.focus();
  }
</script>

<tr style:--lane-color={lane.color} data-lane={row.lane}>
  <td class="lead"><span class="lane-name">{name}</span></td>
  <td class="who">
    {#if roster}
      <PickBox
        bind:value={() => choiceOf(assignment), () => {}}
        entries={whoEntries}
        label={`${name}: ${t('setup.driver')}`}
        onchange={pick}
        create={guest('driver:', () => [])}
        {resync}
        {t}
      />
      {#if driving && lane.team}
        <span class="cell-detail">{crewNames(lane).join(', ')}</span>
      {:else if assignment.driver !== null && isTeam(assignment)}
        <ol class="crew">
          {#each crew as member, index (member)}
            <li>
              <span>{driverName(drivers, member)}</span>
              {#if index === 0}<span class="starts">{t('setup.starts')}</span>{/if}
              <span class="buttons-inline">
                {#if index > 0}
                  <IconButton
                    icon={Play}
                    label={t('setup.start_with')}
                    onclick={() => assign(startWith(assignment, member))}
                  />
                {/if}
                <IconButton
                  icon={X}
                  label={t('setup.remove_driver')}
                  onclick={() => assign(removeDriver(assignment, member))}
                />
              </span>
            </li>
          {/each}
        </ol>
      {/if}
      {#if assignment.driver !== null && adding}
        <div class="add">
          <PickBox
            id={`${id}-add`}
            value=""
            entries={addEntries}
            label={`${name}: ${t('setup.add_driver')}`}
            placeholder={t('setup.add_driver')}
            resets
            onchange={add}
            create={guest('', () => crew)}
            {t}
          />
        </div>
      {/if}
    {:else if lane.driver}
      <div class="shown">
        <Avatar driver={lane.driver} />
        <div>
          {lane.team ? shownTeam(lane.team, lane.drivers) : shownName(lane.driver)}
          <!-- Drivers put together on the lane are its name already. -->
          {#if lane.team && lane.team.id !== null}
            <span class="cell-detail">{crewNames(lane).join(', ')}</span>
          {/if}
        </div>
      </div>
    {:else}
      <span class="muted">{t('setup.no_driver')}</span>
    {/if}
    {#if row.gap}<div class="gap-line">{@render gap()}</div>{/if}
  </td>
  <td class="car">
    {#if roster}
      <PickBox
        bind:value={() => (assignment.car === null ? '' : String(assignment.car)), () => {}}
        entries={carEntries}
        label={`${name}: ${t('setup.car')}`}
        onchange={(value) => assign({ ...assignment, car: idOf(value) })}
        {resync}
        {t}
      />
    {:else if lane.car}
      {lane.car.name}
    {:else}
      <span class="muted">{t('setup.no_car')}</span>
    {/if}
    {#if row.fuel && !driving}<div class="fuel"><FuelBar fuel={row.fuel} {t} label /></div>{/if}
  </td>
  {#if withGaps}
    <td class="gap">
      {#if row.gap}{@render gap()}{:else}<span class="muted">–</span>{/if}
    </td>
  {/if}
  {#if withReady}
    <td class="ready">
      {#if row.ready !== null}
        <ReadyToggle lane={row.lane} {name} ready={row.ready} {canMark} {send} {t} />
      {:else}
        <span class="muted">–</span>
      {/if}
    </td>
  {/if}
  {#if roster}
    <td class="act">
      {#if assignment.driver !== null}
        {#if !driving}
          <button
            type="button"
            class="small"
            bind:this={teamButton}
            title={t('setup.add_driver')}
            aria-label={`${name}: ${t('setup.add_driver')}`}
            aria-expanded={adding}
            onclick={toggleAdding}
          >
            <UserPlus aria-hidden="true" /><span class="compact-text">{t('setup.team')}</span>
          </button>
        {:else if onLane}
          <div class="row-actions">
            <IconButton
              icon={ArrowDownToLine}
              label={t('field.off_lane', { name: entrantName(onLane), lane: name })}
              onclick={() => onplace?.(onLane, null)}
            />
          </div>
        {/if}
      {/if}
    </td>
  {/if}
</tr>

{#snippet gap()}
  {#if row.gap}
    <strong>{startGapText(row.gap.gap_ms, t)}</strong>
    <span class="cell-detail">
      {row.gap.best_ms === null
        ? qualifyingBestText(null, t)
        : `${t('pursuit.qualifying_best')} ${qualifyingBestText(row.gap.best_ms, t)}`}
    </span>
  {/if}
{/snippet}

<style>
  /* A photo has no line of text to stand on: the lane and the car are level
     with its middle, as the name is. */
  tr:has(.shown) > td {
    vertical-align: middle;
  }

  .shown {
    display: flex;
    align-items: center;
    gap: 10px;
    font-weight: 600;
  }

  .shown .cell-detail {
    font-weight: 400;
  }

  .crew {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 6px 0 0;
    padding-left: 1.6em;
  }

  /* On the line of the entry's number. */
  .crew li > :global(*) {
    vertical-align: baseline;
  }

  .crew :global(button) {
    margin-left: 4px;
    padding: 4px 7px;
    font-size: var(--text-sm);
  }

  /* Never one without the other at the end of a line. */
  .buttons-inline {
    white-space: nowrap;
  }

  .starts {
    font-size: 0.85em;
    color: var(--muted);
  }

  .add,
  .fuel {
    margin-top: 6px;
  }

  .gap-line {
    margin-top: 6px;
    font-size: var(--text-md);
  }

  td.gap,
  .gap-line {
    font-variant-numeric: tabular-nums;
  }
</style>
