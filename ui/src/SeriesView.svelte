<script lang="ts">
  // The page of a series: its table (rounds as columns, dropped results
  // struck through, each linking to its result), its race days with what
  // counts, who drives regularly, its plan and its scoring; the exports,
  // more days, and the import of a result of another installation.
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Award from '@lucide/svelte/icons/award';
  import Check from '@lucide/svelte/icons/check';
  import FileBraces from '@lucide/svelte/icons/file-braces';
  import FileSpreadsheet from '@lucide/svelte/icons/file-spreadsheet';
  import Lock from '@lucide/svelte/icons/lock';
  import LockOpen from '@lucide/svelte/icons/lock-open';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Printer from '@lucide/svelte/icons/printer';
  import Trash from '@lucide/svelte/icons/trash';
  import X from '@lucide/svelte/icons/x';
  import DatesFields from './DatesFields.svelte';
  import DayTable from './DayTable.svelte';
  import IconButton from './IconButton.svelte';
  import PrintHeader from './PrintHeader.svelte';
  import SeriesImport from './SeriesImport.svelte';
  import {
    seriesExportUrl,
    type Api,
    type Evening,
    type PrintSettings,
    type SeriesDetail,
  } from './lib/api';
  import { appearance } from './lib/appearance/state.svelte';
  import { shownName } from './lib/driverNames';
  import type { Language, Translate } from './lib/i18n';
  import { pageUrl, seriesUrl } from './lib/menu';
  import { printTrackLogo, printoutLogos } from './lib/printLogo';
  import { daysOf, plannedDates, planText, type DateRow, type DayActs } from './lib/raceDay';
  import { withName } from './lib/results';
  import { cellText, pointsText, roundLabel } from './lib/series';

  let {
    detail,
    days,
    acts,
    api,
    mayEdit,
    busy,
    tracks,
    raceName,
    printSettings,
    change,
    failed,
    onerror,
    onedit,
    oncertificates,
    onremove,
    onback,
    t,
    language,
  }: {
    detail: SeriesDetail;
    /** Every race day; those of the series are shown. */
    days: readonly Evening[];
    acts: DayActs;
    api: Api;
    mayEdit: boolean;
    busy: boolean;
    tracks: readonly { id: string; name: string }[];
    raceName: (id: string) => string;
    printSettings: PrintSettings | null;
    change: (work: () => Promise<unknown>) => Promise<boolean>;
    failed: (problem: unknown) => string;
    onerror: (text: string | null) => void;
    onedit: () => void;
    oncertificates: () => void;
    onremove: () => void;
    onback: () => void;
    t: Translate;
    language: Language;
  } = $props();

  const shown = $derived(detail.series);
  const editable = $derived(mayEdit && !shown.closed);
  const own = $derived(daysOf(days, shown.id));
  const resultOf = (id: number | null | undefined) =>
    detail.results.find((result) => result.id === id) ?? null;
  const roundOf = (day: Evening) => shown.rounds.find((round) => round.evening === day.id);
  const resultHref = (id: number) => pageUrl('results', { kind: 'view', id: String(id) });
  const trackName = (id: string) => tracks.find((track) => track.id === id)?.name ?? id;

  /** Who drives regularly, once the names are there: only race control
   * reads the drivers. */
  let names = $state<string[]>([]);
  $effect(() => {
    const entrants = shown.entrants;
    if (!mayEdit) return;
    Promise.all([api.drivers(), api.teams()]).then(
      ([drivers, teams]) => {
        names = entrants.flatMap(({ driver, team }) => {
          const list: { id: number; name: string }[] = team == null ? drivers : teams;
          return list.find((each) => each.id === (team ?? driver))?.name ?? [];
        });
      },
      () => (names = []),
    );
  });

  let dates = $state<DateRow[]>([]);
  async function addDates(event: SubmitEvent) {
    event.preventDefault();
    const planned = plannedDates(dates);
    if (await change(() => api.planEvenings(shown.id, planned))) dates = [];
  }
</script>

<section class="series">
  <div class="actions no-print">
    <button onclick={onback}><ArrowLeft />{t('table.back')}</button>
    <button onclick={() => window.print()}><Printer />{t('results.print')}</button>
    <a
      class="button"
      href={seriesUrl(shown.id, 'certificates')}
      onclick={(event) => {
        event.preventDefault();
        oncertificates();
      }}
    >
      <Award />{t('results.certificates')}
    </a>
    <a class="button" href={seriesExportUrl(shown.id, 'json')} download>
      <FileBraces />{t('results.export_json')}
    </a>
    <a class="button" href={seriesExportUrl(shown.id, 'csv')} download>
      <FileSpreadsheet />{t('results.export_csv')}
    </a>
    {#if mayEdit}
      {#if !shown.closed}
        <button onclick={onedit}><Pencil />{t('series.edit')}</button>
        <button onclick={() => change(() => api.closeSeries(shown.id, true))}>
          <Lock />{t('series.close')}
        </button>
      {:else}
        <button onclick={() => change(() => api.closeSeries(shown.id, false))}>
          <LockOpen />{t('series.reopen')}
        </button>
      {/if}
      <button class="danger" onclick={onremove}><Trash />{t('series.delete')}</button>
    {/if}
  </div>

  <article class="sheet">
    <PrintHeader
      {t}
      logos={printoutLogos(
        printSettings,
        printTrackLogo(printSettings),
        appearance.logo('display', 'light'),
      )}
    />
    <h2>
      {shown.name}
      {#if shown.closed}<span class="state-badge">{t('series.closed')}</span>{/if}
    </h2>
    <h3>{t('series.standings')}</h3>
    {#if detail.table.rows.length === 0}
      <p class="muted">{t('series.no_results')}</p>
    {:else}
      <div class="table-frame">
        <table class="standings">
          <thead>
            <tr>
              <th class="num">{t('results.column.position')}</th>
              <th>{t(shown.kind === 'teams' ? 'series.team' : 'results.column.driver')}</th>
              <th class="num">{t('series.total')}</th>
              {#each shown.rounds as round, index (round.id)}
                <th class="num">
                  {#if round.race !== null}
                    <a class="title" href={resultHref(round.race)}>
                      {roundLabel(round, index, t)}
                    </a>
                  {:else}
                    {roundLabel(round, index, t)}
                  {/if}
                </th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#each detail.table.rows as row (row.competitor.id)}
              <tr>
                <td class="num">{row.place}.</td>
                <td>{shownName(row.competitor)}</td>
                <td class="num total">{row.total}</td>
                {#each row.cells as cell, index (index)}
                  <td
                    class="num"
                    class:dropped={cell.dropped}
                    title={cell.bonus > 0
                      ? t('series.with_bonus', { points: cell.bonus })
                      : undefined}
                  >
                    {#if cell.dropped}<s>{cellText(cell)}</s>{:else}{cellText(cell)}{/if}
                  </td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <p class="hint">{t('series.legend')}</p>
    {/if}

    <h3>{t('race_days.title_days')}</h3>
    <DayTable
      days={own}
      {acts}
      {mayEdit}
      {busy}
      {trackName}
      series
      {results}
      label={t('race_days.title_days')}
      empty={t('series.no_rounds')}
      {t}
      {language}
    />

    {#if editable}
      <p class="hint no-print">
        <a class="title" href={pageUrl('results')}>{t('series.assign_hint')}</a>
      </p>
    {/if}

    {#if names.length > 0}
      <h3>
        {t(shown.kind === 'teams' ? 'series.regular_teams' : 'series.regular_drivers')}
        <span class="muted">{names.length}</span>
      </h3>
      <p>{names.join(', ')}</p>
    {/if}

    <h3>{t('race_day.plan')}</h3>
    {#if shown.plan.length === 0}
      <p class="muted">{t('series.no_plan')}</p>
    {:else}
      <p>{planText(shown.plan, raceName, t)}</p>
    {/if}

    <h3>{t('series.scheme')}</h3>
    <dl class="facts">
      <dt>{t('series.kind')}</dt>
      <dd>{t(`series.kind.${shown.kind}`)}</dd>
      <dt>{t('series.points')}</dt>
      <dd>
        {shown.scheme.linear ? t('series.linear') : pointsText(shown.scheme.points ?? []) || '–'}
        {#if shown.scheme.fastest_lap}
          · {t('series.bonus_fastest_lap', { points: shown.scheme.fastest_lap })}
        {/if}
        {#if shown.scheme.pole}· {t('series.bonus_pole', { points: shown.scheme.pole })}{/if}
        {#if shown.scheme.participation}
          · {t('series.bonus_participation', { points: shown.scheme.participation })}
        {/if}
      </dd>
      <dt>{t('series.drop_results')}</dt>
      <dd>{shown.drop_results}</dd>
      <dt>{t('series.tie_break')}</dt>
      <dd>{t(`series.tie_break.${shown.tie_break}`)}</dd>
    </dl>
  </article>

  {#if editable}
    <form class="panel wide form no-print" onsubmit={addDates}>
      <h3>{t('series.add_round')}</h3>
      <DatesFields bind:rows={dates} {tracks} before={own.length} {t} />
      {#if dates.length > 0}
        <div class="buttons">
          <button class="primary" type="submit"><Check />{t('action.save')}</button>
          <button type="button" onclick={() => (dates = [])}><X />{t('action.cancel')}</button>
        </div>
      {/if}
    </form>

    <SeriesImport series={shown} {api} {change} {failed} {onerror} {t} {language} />
  {/if}
</section>

{#snippet results(day: Evening)}
  {@const round = roundOf(day)}
  {@const race = resultOf(round?.race)}
  {@const qualifying = resultOf(round?.qualifying)}
  <span class="slots">
    {#each [{ result: race, name: t('series.race_result') }, { result: qualifying, name: t('series.qualifying_result') }] as { result, name } (name)}
      {#if result}
        <span class="slot">
          <a class="title" href={resultHref(result.id)}>{withName(result.name, name, t)}</a>
          {#if result.imported}<span class="muted">({t('series.imported')})</span>{/if}
          {#if editable}
            <span class="no-print">
              <IconButton
                icon={X}
                label={t('series.unassign')}
                onclick={() => change(() => api.unassignFromSeries(shown.id, result.id))}
              />
            </span>
          {/if}
        </span>
      {/if}
    {/each}
    {#if !race && !qualifying}<span class="muted">–</span>{/if}
  </span>
{/snippet}

<style>
  .series {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .danger {
    margin-left: auto;
  }

  .standings .total {
    font-weight: 700;
  }

  .standings .dropped {
    color: var(--muted);
  }

  .slots {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem 0.75rem;
  }

  .slot {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  @media print {
    .no-print {
      display: none;
    }

    .sheet table {
      break-inside: avoid;
    }
  }
</style>
