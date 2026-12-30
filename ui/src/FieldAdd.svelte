<script lang="ts">
  // The line below race control's list of drivers in setup, the same for
  // every kind of run: a field that adds the driver or team picked (or a
  // guest typed) at once, the whole club, and emptying the list. The forms
  // of a series and of a race day have it below their own lists, `only` with
  // the drivers or the teams a series takes. In a practice under way the list
  // is not emptied: everyone would leave the lanes.
  import Trash from '@lucide/svelte/icons/trash';
  import Users from '@lucide/svelte/icons/users';
  import IconButton from './IconButton.svelte';
  import PickBox from './PickBox.svelte';
  import { confirmDialog } from './lib/confirm';
  import { withPickNames } from './lib/driverNames';
  import type { SeriesKind } from './lib/api';
  import { entrantFor, wholeClub, type Roster } from './lib/field';
  import { driverEntries, typedGuest } from './lib/guests';
  import type { Translate } from './lib/i18n';
  import { availableDrivers, availableTeams, entrantInputs } from './lib/meeting';
  import { idEntries } from './lib/pick';
  import type { ClientMessage, FieldEntry } from './lib/protocol';

  let {
    field,
    roster,
    enter,
    only = null,
    driving = false,
    send,
    t,
  }: {
    field: FieldEntry[];
    roster: Roster;
    /** Makes a guest of a name typed and answers the driver's id
     * (RaceSetup.svelte). */
    enter: (name: string, taken: readonly number[]) => Promise<number | null>;
    only?: SeriesKind | null;
    /** A practice is under way. */
    driving?: boolean;
    send: (message: ClientMessage) => void;
    t: Translate;
  } = $props();

  const drivers = $derived(withPickNames(roster.drivers));
  const list = $derived(entrantInputs(field));
  /** Everyone in the list, a team's drivers too. */
  const taken = $derived(list.flatMap((each) => [each.driver, ...(each.co_drivers ?? [])]));
  const entries = $derived([
    ...(only === 'drivers'
      ? []
      : idEntries(availableTeams(roster.teams, list), {
          prefix: 'team:',
          group: t('teams.title'),
        })),
    ...(only === 'teams' ? [] : driverEntries(availableDrivers(drivers, list), t, 'driver:')),
  ]);
  const label = $derived(
    t(only === 'teams' ? 'field.add_team' : only ? 'setup.add_driver' : 'field.add'),
  );
  const club = $derived(wholeClub(field, roster));

  const guest = {
    label: (text: string) => {
      const name = typedGuest(text, roster.drivers, drivers);
      return name === null ? null : t('guest.enter', { name });
    },
    run: async (text: string) => {
      const driver = await enter(text, taken);
      return driver === null ? null : `driver:${driver}`;
    },
  };

  function add(value: string) {
    const entrant = entrantFor(value, roster);
    if (entrant) send({ type: 'add_entrants', entrants: [entrant] });
  }

  async function clear() {
    const question = t('field.clear_question', { count: field.length });
    if (await confirmDialog(t, question, { confirm: t('field.clear'), danger: true })) {
      send({ type: 'set_entrants', entrants: [] });
    }
  }
</script>

<div class="field-add">
  <div class="pick">
    <PickBox
      value=""
      {entries}
      {label}
      placeholder={label}
      resets
      onchange={add}
      create={only === 'teams' ? undefined : guest}
      {t}
    />
  </div>
  <!-- Never one without the other on a line. -->
  <div class="buttons">
    {#if only !== 'teams'}
      <button
        type="button"
        title={t('field.add_club_hint')}
        disabled={club.length === 0}
        onclick={() => send({ type: 'add_entrants', entrants: club })}
      >
        <Users aria-hidden="true" />{t('field.add_club')}
      </button>
    {/if}
    {#if field.length > 0 && !driving}
      <IconButton icon={Trash} label={t('field.clear')} onclick={clear} />
    {/if}
  </div>
</div>

<style>
  .field-add {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .buttons {
    display: flex;
    gap: 8px;
  }

  .pick {
    flex: 1 1 14em;
    min-width: 0;
    max-width: 30em;
  }
</style>
