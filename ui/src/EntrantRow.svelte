<script lang="ts">
  // A driver or team of the list in race control's setup who is not shown
  // by their lane: the place, the name with a team's drivers, the car to
  // choose (with a `roster`, else only to read) and the row's buttons, the
  // last of which takes them off the list (`fixed`: none does). A form with
  // a list of its own puts something else for the place (`lead`) and for a
  // team's drivers (`crew`).
  import type { Snippet } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import IconButton from './IconButton.svelte';
  import PickBox from './PickBox.svelte';
  import { shownName } from './lib/driverNames';
  import type { Roster } from './lib/field';
  import type { Translate } from './lib/i18n';
  import { entrantInputs, entrantName, setCar } from './lib/meeting';
  import { idEntries } from './lib/pick';
  import type { ClientMessage, Entrant } from './lib/protocol';

  let {
    entrant,
    place,
    field,
    roster,
    send,
    actions,
    lead,
    crew,
    fixed = false,
    t,
  }: {
    entrant: Entrant;
    /** Counting from 1. */
    place: number;
    /** The whole list, in race control's order. */
    field: readonly Entrant[];
    roster: Roster | null;
    send: (message: ClientMessage) => void;
    /** Buttons before the one that takes them off the list. */
    actions?: Snippet;
    lead?: Snippet;
    crew?: Snippet;
    fixed?: boolean;
    t: Translate;
  } = $props();

  const name = $derived(entrantName(entrant));
  const id = $derived(entrant.driver.id);
  const guest = $derived(
    !entrant.team && roster?.drivers.some((driver) => driver.id === id && driver.guest),
  );
  const carEntries = $derived([
    { value: '', text: t('setup.no_car') },
    ...idEntries(roster?.cars ?? []),
  ]);

  function chooseCar(value: string) {
    const car = value === '' ? null : Number(value);
    send({ type: 'set_entrants', entrants: setCar(entrantInputs([...field]), id, car) });
  }
</script>

<tr data-driver={id}>
  <td class="lead">
    {#if lead}{@render lead()}{:else}{place}{/if}
  </td>
  <td class="who name">
    {name}
    {#if guest}
      <span class="tag">{t('guest.mark')}</span>
    {/if}
    {#if entrant.team && crew}
      {@render crew()}
    {:else if entrant.team}
      <span class="cell-detail">{(entrant.drivers ?? []).map(shownName).join(', ')}</span>
    {/if}
  </td>
  <td class="car">
    {#if roster}
      <PickBox
        value={entrant.car ? String(entrant.car.id) : ''}
        entries={carEntries}
        label={`${name}: ${t('setup.car')}`}
        onchange={chooseCar}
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
      <div class="row-actions">
        {@render actions?.()}
        {#if !fixed}
          <IconButton
            icon={X}
            label={t('meeting.remove')}
            onclick={() => send({ type: 'remove_entrant', driver: id })}
          />
        {/if}
      </div>
    </td>
  {/if}
</tr>

<style>
  .name {
    font-weight: 600;
  }

  .name .cell-detail {
    font-weight: 400;
  }
</style>
