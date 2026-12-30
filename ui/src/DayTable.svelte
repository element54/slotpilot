<script lang="ts">
  // Race days in a table: those of the Dates tab, with their series below
  // the name, or those of one series on its page (`series`), which adds
  // what counts (`results`).
  import type { Snippet } from 'svelte';
  import DataTable from './DataTable.svelte';
  import DayActions from './DayActions.svelte';
  import type { Evening } from './lib/api';
  import { formatDate, formatWhen } from './lib/format';
  import type { Language, Translate } from './lib/i18n';
  import { dayUrl } from './lib/menu';
  import { dayTitle, withoutResult, type DayActs } from './lib/raceDay';
  import type { Column } from './lib/table';

  let {
    days,
    acts,
    mayEdit,
    busy,
    trackName,
    series = false,
    results,
    label,
    empty,
    loading = false,
    toolbar,
    t,
    language,
  }: {
    days: readonly Evening[];
    acts: DayActs;
    mayEdit: boolean;
    busy: boolean;
    trackName: (id: string) => string;
    series?: boolean;
    results?: Snippet<[Evening]>;
    label: string;
    empty: string;
    loading?: boolean;
    toolbar?: Snippet;
    t: Translate;
    language: Language;
  } = $props();

  const title = (day: Evening) =>
    series && day.name.trim() === ''
      ? t('series.round_number', { number: day.day.round?.number ?? 0 })
      : dayTitle(day, t);
  /** The day planned, else the one it was driven on. */
  const when = (day: Evening) => day.day.date ?? day.started_at;

  function dateText(day: Evening): string {
    if (day.day.date !== null) return formatDate(day.day.date, language, 'full');
    return day.started_at === null ? t('race_day.no_date') : formatWhen(day.started_at, language);
  }
  const trackText = (day: Evening) => (day.day.track === null ? null : trackName(day.day.track));

  const columns = $derived<Column<Evening>[]>([
    { id: 'name', label: t('race_day.name'), sort: title },
    {
      id: 'date',
      label: t('race_day.date'),
      sort: when,
      text: dateText,
    },
    {
      id: 'track',
      label: t('race_day.track'),
      text: (day) => trackText(day) ?? '–',
    },
    ...(results ? [{ id: 'results', label: t('race_day.results') }] : []),
    { id: 'actions', label: '' },
  ]);

  /** The next to drive: the one under way, else the first planned. */
  const next = $derived(
    days.find((day) => day.status === 'under_way') ?? days.find((day) => day.status === 'planned'),
  );
</script>

<div class="days">
  <DataTable
    rows={days}
    {columns}
    key={(day) => day.id}
    {t}
    {label}
    {empty}
    {loading}
    {toolbar}
    rowOpen={acts.view}
    rowClass={(day) => (day.status === 'cancelled' ? 'day cancelled' : 'day')}
    search={false}
  >
    {#snippet cell(day, column)}
      {#if column.id === 'name'}
        <a
          class="title"
          href={dayUrl(day.id)}
          onclick={(event) => {
            event.preventDefault();
            acts.view(day);
          }}
        >
          {title(day)}
        </a>
        {#if day.status === 'under_way'}
          <span class="state-badge running">{t('evening.open_badge')}</span>
        {:else if day.status === 'cancelled'}
          <span class="tag">{t('race_day.cancelled')}</span>
        {:else if withoutResult(day)}
          <span class="tag">{t('race_day.no_result')}</span>
        {/if}
        {#if !series && day.day.round !== null && day.name.trim() !== ''}
          <span class="cell-detail">{day.day.round.series_name}</span>
        {/if}
        <!-- With little room in place of the columns, so that "Drive" is in sight. -->
        <span class="cell-detail narrow">
          {[dateText(day), trackText(day)].filter((each) => each !== null).join(' · ')}
        </span>
      {:else if column.id === 'results'}
        {@render results?.(day)}
      {:else if column.text}
        {column.text(day)}
      {:else}
        <div class="row-actions">
          <DayActions {day} {acts} {mayEdit} {busy} primary={day === next} {t} />
        </div>
      {/if}
    {/snippet}
  </DataTable>
</div>

<style>
  .days :global(tr.cancelled > td:not(:last-child)) {
    color: var(--muted);
  }

  .days .narrow {
    display: none;
  }

  .days {
    container-type: inline-size;
  }

  @container (max-width: 640px) {
    .days .narrow {
      display: block;
    }

    /* The date and the track. */
    .days :global(:is(th, td):is(:nth-child(2), :nth-child(3))) {
      display: none;
    }

    .days .row-actions {
      flex-wrap: wrap;
      justify-content: end;
      min-width: 8.5em;
    }
  }

  @media print {
    .days .row-actions {
      display: none;
    }
  }
</style>
