<script lang="ts">
  // Dates of race days in a form, several at once: from a first date in a
  // rhythm, or one by one; then each with its name and track. The track for
  // all is only a quick way to choose it in every row.
  import CalendarPlus from '@lucide/svelte/icons/calendar-plus';
  import Plus from '@lucide/svelte/icons/plus';
  import DeleteButton from './DeleteButton.svelte';
  import HelpTip from './HelpTip.svelte';
  import type { Translate } from './lib/i18n';
  import { limits } from './lib/limits';
  import { recurring, rhythms, type DateRow, type Rhythm } from './lib/raceDay';

  let {
    rows = $bindable(),
    tracks,
    before = 0,
    t,
  }: {
    rows: DateRow[];
    tracks: readonly { id: string; name: string }[];
    /** How many days the series has already. */
    before?: number;
    t: Translate;
  } = $props();

  const id = $props.id();
  let first = $state('');
  let rhythm = $state<Rhythm>('monthly');
  let count = $state<number | null>(6);
  let track = $state('');

  const room = $derived(limits.evenings_at_once - rows.length);
  const found = $derived(recurring(first, rhythm, Math.min(count ?? 0, room)));

  function addAll() {
    const known = rows.map((row) => row.date);
    const added = found.filter((date) => !known.includes(date));
    rows.push(...added.map((date) => ({ date, name: '', track })));
    rows.sort((a, b) => (a.date || '9999').localeCompare(b.date || '9999'));
  }
</script>

<div class="generate">
  <label>
    <span>{t('race_day.first_date')}</span>
    <input type="date" bind:value={first} />
  </label>
  <div class="labelled">
    <span class="with-help">
      <label for={`${id}-rhythm`}>{t('race_day.rhythm')}</label>
      <HelpTip {t} topic={t('race_day.rhythm')} text={t('race_day.rhythm_hint')} />
    </span>
    <select id={`${id}-rhythm`} bind:value={rhythm}>
      {#each rhythms as each (each)}
        <option value={each}>{t(`race_day.rhythm.${each}`)}</option>
      {/each}
    </select>
  </div>
  <label>
    <span>{t('race_day.date_count')}</span>
    <input
      type="number"
      min="1"
      max={limits.evenings_at_once}
      bind:value={count}
      onkeydown={(event) => {
        // Enter puts the dates in; it does not save the form.
        if (event.key !== 'Enter') return;
        event.preventDefault();
        addAll();
      }}
    />
  </label>
  <label>
    <span>{t('race_day.track_for_all')}</span>
    <select bind:value={track} onchange={() => rows.forEach((row) => (row.track = track))}>
      <option value="">{t('race_day.any_track')}</option>
      {#each tracks as each (each.id)}
        <option value={each.id}>{each.name}</option>
      {/each}
    </select>
  </label>
  <button type="button" disabled={found.length === 0} onclick={addAll}>
    <CalendarPlus />{t('race_day.add_dates', { count: Math.max(1, Math.min(count ?? 1, room)) })}
  </button>
</div>

{#if rows.length > 0}
  <ul class="dates">
    {#each rows as row, index (row)}
      {@const number = before + index + 1}
      <li>
        <input
          type="date"
          bind:value={row.date}
          aria-label={`${t('series.round_number', { number })}: ${t('race_day.date')}`}
        />
        <input
          bind:value={row.name}
          placeholder={t('series.round_number', { number })}
          maxlength={limits.evening_name_chars}
          aria-label={`${t('series.round_number', { number })}: ${t('race_day.own_name')}`}
          autocomplete="off"
        />
        <select
          bind:value={row.track}
          aria-label={`${t('series.round_number', { number })}: ${t('race_day.track')}`}
        >
          <option value="">{t('race_day.any_track')}</option>
          {#each tracks as each (each.id)}
            <option value={each.id}>{each.name}</option>
          {/each}
        </select>
        <DeleteButton label={t('race_day.remove_date')} onclick={() => rows.splice(index, 1)} />
      </li>
    {/each}
  </ul>
{/if}
<div class="buttons">
  <button
    type="button"
    disabled={room <= 0}
    onclick={() => rows.push({ date: '', name: '', track })}
  >
    <Plus />{t('race_day.add_date')}
  </button>
</div>

<style>
  .generate {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 10px;
  }

  .generate > * {
    flex: 1 1 9em;
    min-width: 0;
  }

  .generate > button {
    flex: 0 0 auto;
  }

  .generate > label:has(input[type='number']) {
    flex: 0 1 5em;
  }

  .dates {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .dates li {
    display: grid;
    grid-template-columns: minmax(0, 10.5em) minmax(0, 1fr) minmax(0, 1fr) auto;
    align-items: center;
    gap: 8px;
  }

  .dates li > * {
    min-width: 0;
    width: 100%;
  }

  @media (max-width: 640px) {
    .dates {
      gap: 14px;
    }

    .dates li {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) auto;
    }

    .dates li > select {
      grid-area: 2 / 1 / auto / span 2;
    }
  }
</style>
