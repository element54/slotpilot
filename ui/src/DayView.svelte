<script lang="ts">
  // The page of a race day: planned, who drives and by which plan; done only
  // by results put there by hand, those and the table of its series; begun,
  // its overview (a row per driver: the place in the final race, pole, best
  // lap, a column per section linking to its result) and the plan with
  // what is missing; print, exports and certificates.
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Award from '@lucide/svelte/icons/award';
  import FileBraces from '@lucide/svelte/icons/file-braces';
  import FileSpreadsheet from '@lucide/svelte/icons/file-spreadsheet';
  import Printer from '@lucide/svelte/icons/printer';
  import Repeat from '@lucide/svelte/icons/repeat';
  import DayActions from './DayActions.svelte';
  import IconButton from './IconButton.svelte';
  import PrintHeader from './PrintHeader.svelte';
  import SeriesStandings from './SeriesStandings.svelte';
  import {
    eveningExportUrl,
    type Api,
    type EveningDetail,
    type PrintSettings,
    type SeriesDetail,
  } from './lib/api';
  import { appearance } from './lib/appearance/state.svelte';
  import { shownName } from './lib/driverNames';
  import {
    cellText,
    missingSections,
    placeText,
    sectionTitle,
    type SnapshotEvening,
  } from './lib/evening';
  import { formatDate, formatSeconds, formatWhen } from './lib/format';
  import type { Language, Translate } from './lib/i18n';
  import { pageUrl, dayUrl, seriesUrl } from './lib/menu';
  import { dayTrackLogo, printoutLogos } from './lib/printLogo';
  import {
    dayTitle,
    dayTrack,
    mayReopen,
    offProblems,
    planText,
    type DayActs,
  } from './lib/raceDay';
  import { withName } from './lib/results';

  let {
    detail,
    series,
    live,
    acts,
    api,
    mayEdit,
    busy,
    trackName,
    raceName,
    printSettings,
    onrepeat,
    oncertificates,
    onseries,
    onback,
    t,
    language,
  }: {
    detail: EveningDetail;
    /** Its series, if it is of one. */
    series: SeriesDetail | null;
    /** The day under way or just closed, as the snapshot has it. */
    live: SnapshotEvening | null;
    acts: DayActs;
    api: Api;
    mayEdit: boolean;
    busy: boolean;
    trackName: (id: string) => string;
    raceName: (id: string) => string;
    printSettings: PrintSettings | null;
    /** Opens the day again to repeat a section. */
    onrepeat: (section: number) => void;
    oncertificates: () => void;
    onseries: (series: number) => void;
    onback: () => void;
    t: Translate;
    language: Language;
  } = $props();

  const shown = $derived(detail.evening);
  const track = $derived(dayTrack(shown, trackName));
  const overview = $derived(detail.overview);
  const begun = $derived(shown.started_at !== null);
  const round = $derived(shown.day.round);
  const problems = $derived(mayEdit && live?.id === shown.id ? offProblems(live, t) : []);
  const missing = $derived(
    missingSections(overview.sections)
      .map((index) => sectionTitle(overview.sections[index], index, t))
      .join(', '),
  );
  const resultHref = (id: number) => pageUrl('results', { kind: 'view', id: String(id) });

  /** The results put there by hand, of a day that never began. */
  const given = $derived.by(() => {
    if (begun) return [];
    const own = series?.series.rounds.find((each) => each.id === round?.round);
    return (['qualifying', 'race'] as const).flatMap((kind) => {
      const result = own?.[kind] ?? null;
      return result === null ? [] : [{ kind, result }];
    });
  });
  /** It is still to drive: later nothing planned for it is of interest. */
  const ahead = $derived(!begun && shown.status !== 'done');

  /** Who is planned; only race control reads the drivers. */
  let names = $state<string[]>([]);
  $effect(() => {
    const entrants = shown.day.entrants;
    if (!mayEdit || !ahead) return;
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
</script>

{#snippet standings()}
  {#if series !== null && round !== null && series.table.rows.length > 0}
    <h3>{round.series_name}: {t('series.standings')}</h3>
    <SeriesStandings detail={series} round={round.round} {t} />
  {/if}
{/snippet}

<section class="evening">
  <div class="actions no-print">
    <button onclick={onback}><ArrowLeft />{t('table.back')}</button>
    {#if begun}
      <button onclick={() => window.print()}><Printer />{t('results.print')}</button>
      <a
        class="button"
        href={dayUrl(shown.id, 'certificates')}
        onclick={(event) => {
          event.preventDefault();
          oncertificates();
        }}
      >
        <Award />{t('results.certificates')}
      </a>
      <a class="button" href={eveningExportUrl(shown.id, 'json')} download>
        <FileBraces />{t('results.export_json')}
      </a>
      <a class="button" href={eveningExportUrl(shown.id, 'csv')} download>
        <FileSpreadsheet />{t('results.export_csv')}
      </a>
    {/if}
    <DayActions day={shown} {acts} {mayEdit} {busy} primary page {t} />
  </div>

  {#each problems as problem (problem)}
    <p class="warning no-print" role="status">{problem}</p>
  {/each}

  <article class="sheet">
    <PrintHeader
      {t}
      logos={printoutLogos(
        printSettings,
        dayTrackLogo(printSettings, detail),
        appearance.logo('display', 'light'),
      )}
    />
    <h2>
      {dayTitle(shown, t)}
      <span class="state-badge">
        {#if shown.status === 'under_way'}{t('evening.open_badge')}
        {:else if shown.status === 'done'}{t('evening.finished')}
        {:else if shown.status === 'cancelled'}{t('race_day.cancelled')}
        {:else}{t('race_day.planned')}{/if}
      </span>
    </h2>
    <dl class="facts">
      {#if round !== null}
        <dt>{t('series.assigned')}</dt>
        <dd>
          <a
            class="title"
            href={seriesUrl(round.series)}
            onclick={(event) => {
              event.preventDefault();
              onseries(round.series);
            }}
          >
            {round.series_name}
          </a>
          · {t('series.round_number', { number: round.number })}
        </dd>
      {/if}
      {#if shown.day.date !== null}
        <dt>{t('race_day.date')}</dt>
        <dd>{formatDate(shown.day.date, language, 'full')}</dd>
      {/if}
      {#if track !== null}
        <dt>{t('race_day.track')}</dt>
        <dd>{track}</dd>
      {/if}
      {#if shown.started_at !== null}
        <dt>{t('evening.started')}</dt>
        <dd>{formatWhen(shown.started_at, language)}</dd>
      {/if}
      {#if shown.finished_at !== null}
        <dt>{t('evening.finished')}</dt>
        <dd>{formatWhen(shown.finished_at, language)}</dd>
      {/if}
      {#if ahead && names.length > 0}
        <dt>{t('race_day.place.drivers')}</dt>
        <dd>{names.join(', ')}</dd>
      {/if}
    </dl>
    {#if begun}
      {#if missing !== ''}
        <p><strong>{t('evening.missing', { sections: missing })}</strong></p>
      {/if}

      <h3>{t('evening.overview')}</h3>
      {#if overview.rows.length === 0}
        <p class="muted">{t('evening.no_rows')}</p>
      {:else}
        {#if overview.final_race === null}
          <p class="muted">{t('evening.no_race')}</p>
        {:else if !overview.final_decided}
          <p class="hint">{t('evening.final_open')}</p>
        {/if}
        <div class="table-frame">
          <table class="overview">
            <thead>
              <tr>
                <th class="num">{t('evening.column.place')}</th>
                <th>{t('evening.column.name')}</th>
                <th class="num">{t('evening.column.best')}</th>
                {#each overview.sections as section, index (index)}
                  <th class="num" class:final={index === overview.final_race}>
                    {#if section.result !== null}
                      <a class="title" href={resultHref(section.result)}>
                        {sectionTitle(section, index, t)}
                      </a>
                    {:else}
                      <span class="muted">{sectionTitle(section, index, t)}</span>
                    {/if}
                  </th>
                {/each}
              </tr>
            </thead>
            <tbody>
              {#each overview.rows as row (row.competitor.key)}
                <tr>
                  <td class="num total">{placeText(row, t)}</td>
                  <td>
                    {shownName(row.competitor)}
                    {#if row.pole}
                      <span class="mark" title={t('evening.pole_mark')}>
                        {t('evening.column.pole')}
                      </span>
                    {/if}
                  </td>
                  <td class="num" class:fastest={row.fastest_lap}>
                    <span title={row.fastest_lap ? t('evening.fastest_mark') : undefined}>
                      {formatSeconds(row.best_lap_s)}
                    </span>
                  </td>
                  {#each row.cells as cell, index (index)}
                    <td class="num" class:final={index === overview.final_race}>
                      {cellText(cell, overview.sections[index].kind, t)}
                    </td>
                  {/each}
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        <p class="hint">{t('evening.legend')}</p>
      {/if}

      {@render standings()}

      <h3>{t('evening.plan')}</h3>
      <ol class="plan">
        {#each overview.sections as section, index (index)}
          <li>
            <strong>{sectionTitle(section, index, t)}</strong>
            <span class="state-badge" class:muted={section.status !== 'done'}>
              {t(`evening.status.${section.status}`)}
            </span>
            {#if section.result !== null}
              <a class="title" href={resultHref(section.result)}>
                {withName(section.name, formatWhen(section.started_at ?? '', language), t)}
              </a>
            {:else if section.status === 'done'}
              <span class="muted">{t('evening.result_gone')}</span>
            {/if}
            {#if mayEdit && !busy && mayReopen(shown) && section.status !== 'pending'}
              <span class="no-print">
                <IconButton
                  icon={Repeat}
                  label={t('race_day.repeat_section')}
                  onclick={() => onrepeat(index)}
                />
              </span>
            {/if}
          </li>
        {/each}
      </ol>
    {:else}
      {#if given.length > 0}
        <h3>{t('race_day.results')}</h3>
        <p>
          {#each given as { kind, result }, index (kind)}
            {#if index > 0}·{/if}
            <a class="title" href={resultHref(result)}>{t(`kind.${kind}`)}</a>
          {/each}
        </p>
      {/if}
      {#if ahead}
        <h3>{t('evening.plan')}</h3>
        {#if shown.day.plan.length === 0}
          <p class="muted">{t('series.no_plan')}</p>
        {:else}
          <p>{planText(shown.day.plan, raceName, t)}</p>
        {/if}
      {:else}
        {@render standings()}
      {/if}
    {/if}
  </article>
</section>

<style>
  .evening {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  h2 .state-badge {
    font-size: var(--text-md, 1rem);
    vertical-align: middle;
  }

  .sheet > dl {
    margin-block: 1em;
  }

  .overview .total {
    font-weight: 700;
  }

  .overview .final {
    font-weight: 600;
  }

  .overview .fastest {
    color: var(--fastest);
    font-weight: 700;
  }

  .mark {
    margin-left: 0.5em;
    font-size: 0.8em;
    font-weight: 700;
    color: var(--accent);
  }

  .plan {
    margin: 0;
    padding-left: 1.5em;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .plan li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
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
