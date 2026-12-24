<script lang="ts">
  // The races of a data import, by year, each to be left out on its own.
  // There can be thousands: only the years opened are drawn, and a search
  // opens those it finds as long as they are few.
  import type { SourceRace } from '../lib/api';
  import { racesByYear, raceTaken, takeRaces, type Draft } from '../lib/dataImport';
  import { formatDate, formatNumber } from '../lib/format';
  import { localNumber, type Language, type Translate } from '../lib/i18n';
  import Search from '@lucide/svelte/icons/search';

  let {
    t,
    language,
    races,
    names,
    draft,
    onchoose,
  }: {
    t: Translate;
    language: Language;
    races: readonly SourceRace[];
    /** What each name's key stands for. */
    names: ReadonlyMap<string, string>;
    draft: Draft;
    onchoose: (change: Draft) => void;
  } = $props();

  /** So many races are drawn without being asked for. */
  const FEW = 60;

  let query = $state('');
  /** The years opened (`true`) or closed (`false`) by hand. */
  let opened = $state.raw<Record<string, boolean>>({});

  const without = $derived(new Set(draft.without));
  const again = $derived(new Set(draft.again));
  const taken = (race: SourceRace) => raceTaken(race, without, again);

  // Local times without a zone: shown as they are, in no zone of the browser.
  const day = (race: SourceRace) => formatDate(race.started_at.slice(0, 10), language);
  const time = (race: SourceRace) => race.started_at.slice(11, 16);
  const texts = $derived(
    new Map(
      races.map((race) => [
        race.key,
        [
          race.started_at.slice(0, 10),
          day(race),
          race.track ?? '',
          ...race.names.map((key) => names.get(key) ?? ''),
        ].join(' '),
      ]),
    ),
  );
  const years = $derived(racesByYear(races, query, (race) => texts.get(race.key) ?? ''));
  const found = $derived(years.reduce((sum, year) => sum + year.races.length, 0));
  const isOpen = (year: string) => opened[year] ?? found <= FEW;

  function search(text: string) {
    query = text;
    opened = {};
  }

  const all = $derived(years.flatMap((year) => year.races));
  const take = (some: readonly SourceRace[], on: boolean) => onchoose(takeRaces(draft, some, on));
  const amount = (some: readonly SourceRace[]) =>
    t('data_import.races.taken', {
      count: localNumber(some.filter(taken).length),
      total: localNumber(some.length),
    });
</script>

<div class="bar">
  <label class="search">
    <Search />
    <input
      type="search"
      value={query}
      oninput={(event) => search(event.currentTarget.value)}
      placeholder={t('data_import.races.search')}
      aria-label={t('data_import.races.search')}
    />
  </label>
  <button type="button" class="small" onclick={() => take(all, true)}>
    {t('data_import.races.all')}
  </button>
  <button type="button" class="small" onclick={() => take(all, false)}>
    {t('data_import.races.none')}
  </button>
  <span class="muted" role="status">{amount(all)}</span>
</div>

{#if all.length === 0}
  <p class="muted">
    {t(races.length === 0 ? 'data_import.races.empty' : 'data_import.races.no_match')}
  </p>
{/if}
{#each years as { year, races: some } (year)}
  {@const count = some.filter(taken).length}
  <section>
    <div class="year">
      <input
        type="checkbox"
        aria-label={t('data_import.races.year', { year })}
        checked={count === some.length}
        indeterminate={count > 0 && count < some.length}
        onchange={(event) => take(some, event.currentTarget.checked)}
      />
      <button
        type="button"
        class="fold-toggle"
        aria-expanded={isOpen(year)}
        onclick={() => (opened = { ...opened, [year]: !isOpen(year) })}
      >
        {year}
        <span class="muted">{amount(some)}</span>
      </button>
    </div>
    {#if isOpen(year)}
      <div class="table-frame compact">
        <table aria-label="{t('data_import.races.title')} {year}">
          <thead>
            <tr>
              <th><span class="visually-hidden">{t('data_import.source_of.chosen')}</span></th>
              <th scope="col">{t('data_import.races.when')}</th>
              <th scope="col">{t('data_import.races.track')}</th>
              <th scope="col" class="num">{t('data_import.races.names')}</th>
              <th scope="col" class="num">{t('data_import.races.laps')}</th>
              <th scope="col">{t('data_import.races.state')}</th>
            </tr>
          </thead>
          <tbody>
            {#each some as race (race.key)}
              {@const when = `${day(race)}, ${time(race)}`}
              <tr class:left={!taken(race)}>
                <td>
                  <input
                    type="checkbox"
                    aria-label={t('data_import.races.take', { when })}
                    checked={taken(race)}
                    onchange={(event) => take([race], event.currentTarget.checked)}
                  />
                </td>
                <td class="when">
                  {when}
                  <span class="cell-detail">
                    {race.kinds.map((kind) => t(`data_import.run.${kind}`)).join(' + ')}
                  </span>
                </td>
                <td>{race.track ?? ''}</td>
                <td class="num" title={race.names.map((key) => names.get(key) ?? '').join(', ')}>
                  {formatNumber(race.names.length, language)}
                </td>
                <td class="num">
                  {formatNumber(race.laps, language)}
                  {#if !race.with_laps}
                    <span class="cell-detail">{t('data_import.races.no_laps')}</span>
                  {/if}
                </td>
                <td>{t(`data_import.status.${race.status}`)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>
{/each}

<style>
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
  }

  .search {
    position: relative;
    display: flex;
    flex: 1 1 240px;
    flex-direction: row;
    align-items: center;
    max-width: 380px;
  }

  .search :global(svg.lucide) {
    position: absolute;
    left: 10px;
    pointer-events: none;
  }

  .search input {
    flex: 1;
    min-width: 0;
    padding-left: 34px;
    font-weight: 400;
  }

  .year {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .year .muted {
    font-weight: 400;
  }

  .left td {
    color: var(--muted);
  }

  .when {
    white-space: nowrap;
  }
</style>
