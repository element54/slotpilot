<script lang="ts">
  // A race day over a whole display once it is closed, until something else
  // is set up: who won, the pole and the fastest lap, the drivers with what
  // they got in each section, the table of its series and the race day that
  // comes next. Read without a login; a long table shows its top alone, as
  // nobody may be there to scroll. With race control's buttons it says above
  // them what the start begins and who drives (`NextLine.svelte`). In the
  // look of the winner screen (`ResultFrame.svelte`); what fits is in
  // `lib/views/closedDay.ts`.
  import type { Snippet } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import type { Api, Evening, EveningDetail, SeriesDetail } from '../lib/api';
  import { shownName } from '../lib/driverNames';
  import { cellText, placeText } from '../lib/evening';
  import { formatDate, formatSeconds } from '../lib/format';
  import type { Translate } from '../lib/i18n';
  import { poll } from '../lib/poll';
  import type { FieldEntry, Snapshot } from '../lib/protocol';
  import { dayTitle, eveningCaption, eveningName, offProblems } from '../lib/raceDay';
  import { roundLabel } from '../lib/series';
  import { localDay } from '../lib/statistics';
  import { dayAfter, shownParts, topRows } from '../lib/views/closedDay';
  import { oneLine } from '../lib/views/names';
  import DriverName from './DriverName.svelte';
  import NextLine from './NextLine.svelte';
  import ResultFrame from './ResultFrame.svelte';

  interface Props {
    api: Pick<Api, 'evening' | 'evenings' | 'series'>;
    snapshot: Snapshot;
    /** The list of drivers, with and without a lane. */
    field?: readonly FieldEntry[];
    language: string;
    /** Whether race control sees it, and with it why the results do not
     * count as planned. */
    staff?: boolean;
    vintage?: boolean;
    /** Where the track's logo is served; `null`: none is shown. */
    trackLogo?: string | null;
    /** Whether the display shows its logo. */
    showLogo?: boolean;
    /** What stands at the bottom: race control's buttons. */
    footer?: Snippet;
    t: Translate;
  }

  let {
    api,
    snapshot,
    field = [],
    language,
    staff = false,
    vintage = false,
    trackLogo = null,
    showLogo = true,
    footer,
    t,
  }: Props = $props();

  /** The lines of each table, and the height they share, in pixels of the
   * draft. */
  const ROWS = 11;
  const HEIGHT = 490;
  const MOST_ROW = 60;
  /** Its lines where the two stand one above the other, on a screen taller
   * than wide. */
  const STACKED_ROWS = 6;
  /** The sections beside the places: with the series' table, and alone. */
  const PARTS = { beside: 2, alone: 5 };
  /** How often it reads anew what may have changed meanwhile, such as the
   * race days planned, or what did not come. */
  const AGAIN_MS = 30_000;

  const evening = $derived(snapshot.evening!);
  const problems = $derived(staff ? offProblems(evening, t) : []);

  let detail = $state.raw<EveningDetail | null>(null);
  let series = $state.raw<SeriesDetail | null>(null);
  let after = $state.raw<Evening | null>(null);
  /** The day and its series, as text: with each snapshot the same anew. */
  const wanted = $derived(JSON.stringify(evening));
  $effect(() => {
    void wanted;
    const { id, series: own } = evening;
    let current = true;
    const stop = poll(async () => {
      const [day, table, days] = await Promise.all([
        api.evening(id),
        own ? api.series(own.series) : null,
        api.evenings(),
      ]);
      if (!current) return;
      detail = day;
      series = table;
      after = dayAfter(days, own?.series ?? null, localDay(new Date().toISOString()));
    }, AGAIN_MS);
    return () => {
      current = false;
      stop();
    };
  });

  const overview = $derived(detail?.evening.id === evening.id ? detail.overview : null);
  const standings = $derived(
    series !== null && series.series.id === evening.series?.series && series.table.rows.length > 0
      ? series
      : null,
  );
  /** The column of this day in the series' table. */
  const round = $derived(
    standings?.series.rounds.findIndex((each) => each.id === evening.series?.round) ?? -1,
  );
  const tall = new MediaQuery('orientation: portrait', false);
  const room = $derived(tall.current && standings ? STACKED_ROWS : ROWS);
  const drivers = $derived(topRows(overview?.rows ?? [], room));
  const places = $derived(topRows(standings?.table.rows ?? [], room));
  const parts = $derived(
    overview ? shownParts(overview, standings ? PARTS.beside : PARTS.alone) : [],
  );
  const lines = $derived(
    Math.max(...[drivers, places].map(({ rows, more }) => rows.length + (more > 0 ? 1 : 0)), 1),
  );
  const row = $derived(Math.min(MOST_ROW, (HEIGHT - 40 * problems.length) / lines));

  const names = (rows: NonNullable<typeof overview>['rows']) =>
    rows.map((each) => shownName(each.competitor)).join(', ');
  const facts = $derived.by(() => {
    if (overview === null) return [];
    const { rows, final_race, fastest_lap_s } = overview;
    const placed = (place: number) =>
      names(rows.filter((each) => each.place === place && !each.disqualified));
    const all = [
      { label: t('winner.title'), who: final_race === null ? '' : placed(1), time: null },
      { label: t('winner.pole'), who: names(rows.filter((each) => each.pole)), time: null },
      {
        label: t('winner.fastest_lap'),
        who: names(rows.filter((each) => each.fastest_lap)),
        time: fastest_lap_s === null ? null : formatSeconds(fastest_lap_s),
      },
    ];
    return all.filter(({ who }) => who !== '');
  });

  const caption = $derived(
    [
      eveningCaption(evening, t),
      evening.date === null ? null : formatDate(evening.date, language, 'full'),
    ]
      .filter((part) => part !== null)
      .join(' · '),
  );
  const comes = $derived(
    after === null
      ? null
      : t('evening.next_day', {
          name: dayTitle(after, t),
          date:
            after.day.date === null
              ? t('race_day.no_date')
              : formatDate(after.day.date, language, 'full'),
        }),
  );
</script>

{#snippet start()}
  <NextLine {snapshot} {field} closed {t} />
  {@render footer?.()}
{/snippet}

<ResultFrame
  heading={eveningName(evening, t)}
  session={caption}
  badge={t('evening.finished')}
  {vintage}
  {trackLogo}
  {showLogo}
  trackName={snapshot.track.name}
  footer={footer && start}
>
  {#each problems as problem (problem)}
    <p class="problem" role="status">{problem}</p>
  {/each}

  {#if facts.length > 0}
    <div class="facts">
      {#each facts as fact (fact.label)}
        <div class="fact" class:first={fact.label === t('winner.title')}>
          <span class="label">{fact.label}</span>
          <span class="who">
            <span class="name"><DriverName name={oneLine(fact.who)} lines={1} /></span>
            {#if fact.time}<span class="mono fastest">{fact.time}</span>{/if}
          </span>
        </div>
      {/each}
    </div>
  {/if}

  <div class="split" style:--wide-row={row}>
    {#if overview && overview.rows.length === 0}
      <p class="none">{t('evening.no_rows')}</p>
    {:else if overview}
      <section
        class="table drivers columns"
        class:parted={parts.length > 0}
        style:--parts={parts.length}
      >
        <h2>{t('evening.overview')}</h2>
        <div class="row head">
          <span>{t('evening.column.place')}</span>
          <span>{t('evening.column.name')}</span>
          <span class="right">{t('evening.column.best')}</span>
          {#each parts as part (part)}
            <span class="right part">
              {t('evening.section_short', {
                number: part + 1,
                kind: t(`kind.${overview.sections[part].kind}`),
              })}
            </span>
          {/each}
        </div>
        {#each drivers.rows as each (each.competitor.key)}
          <div class="row">
            <span class="pos">{placeText(each, t)}</span>
            <span class="name">
              <DriverName name={oneLine(shownName(each.competitor))} lines={1} least={0.7} />
            </span>
            <span class="right mono" class:fastest={each.fastest_lap}>
              {formatSeconds(each.best_lap_s)}
            </span>
            {#each parts as part (part)}
              <span class="right part">
                {cellText(each.cells[part], overview.sections[part].kind, t)}
              </span>
            {/each}
          </div>
        {/each}
        {#if drivers.more > 0}
          <p class="more">{t('winner.more', { count: drivers.more })}</p>
        {/if}
      </section>
    {/if}

    {#if standings}
      <section class="table series columns" class:alone={!overview}>
        <h2>
          {round < 0
            ? standings.series.name
            : t('series.winner_title', {
                name: standings.series.name,
                round: roundLabel(standings.series.rounds[round], round, t),
              })}
        </h2>
        <div class="row head">
          <span>{t('winner.position')}</span>
          <span>
            {t(standings.series.kind === 'teams' ? 'series.team' : 'evening.column.name')}
          </span>
          <span></span>
          <span class="right">{t('series.total')}</span>
        </div>
        {#each places.rows as each (each.competitor.id)}
          {@const gained = each.cells[round]?.points ?? null}
          <div class="row">
            <span class="pos">{each.place}.</span>
            <span class="name">
              <DriverName name={oneLine(shownName(each.competitor))} lines={1} least={0.7} />
            </span>
            <span class="right mono gained">
              {gained === null ? '' : t('series.gained', { points: gained })}
            </span>
            <span class="right mono total">{each.total}</span>
          </div>
        {/each}
        {#if places.more > 0}
          <p class="more">{t('winner.more', { count: places.more })}</p>
        {/if}
      </section>
    {/if}
  </div>

  {#if comes}<p class="comes">{comes}</p>{/if}
</ResultFrame>

<style>
  .problem,
  .none,
  .more,
  .comes {
    margin: 0;
    flex: none;
    font-size: calc(24 * var(--v));
    line-height: 1.3;
  }

  .problem {
    font-weight: 600;
  }

  .none,
  .more {
    color: var(--muted);
  }

  .comes {
    font-size: calc(32 * var(--v));
    font-weight: 700;
    color: var(--gold);
    text-align: center;
    text-wrap: balance;
  }

  .facts {
    flex: none;
    display: flex;
    gap: calc(16 * var(--v));
  }

  .fact {
    flex: 1 1 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    padding: calc(10 * var(--v)) calc(20 * var(--v));
    border: calc(2 * var(--v)) solid var(--card-border);
    border-radius: calc(12 * var(--v));
    background: var(--surface);
  }

  .fact.first {
    border-color: var(--gold);
  }

  .fact .label {
    font-size: calc(16 * var(--v));
  }

  .who {
    display: flex;
    align-items: baseline;
    gap: calc(16 * var(--v));
    font-size: calc(34 * var(--v));
    line-height: 1.2;
    font-weight: 800;
  }

  .first .who {
    color: var(--gold);
  }

  .name {
    flex: 1;
    min-width: 0;
    font-weight: 700;
  }

  .table {
    --row: var(--wide-row);
    --gap: min(8, 0.14 * var(--row));
    --pad: 16;
    min-width: 0;
    gap: calc(var(--gap) * var(--v)) calc(var(--pad) * var(--v));
  }

  .drivers {
    flex: 1 1 0;
    --columns: minmax(calc((60 + var(--edge)) * var(--v)), max-content) minmax(0, 1fr) max-content;
  }

  .parted {
    --columns: minmax(calc((60 + var(--edge)) * var(--v)), max-content) minmax(0, 1fr) max-content
      repeat(var(--parts), max-content);
  }

  .series {
    flex: 0 0 calc(560 * var(--v));
    --columns: minmax(calc((60 + var(--edge)) * var(--v)), max-content) minmax(0, 1fr) max-content
      max-content;
  }

  .series.alone {
    flex: 1;
  }

  h2 {
    margin: 0;
    min-height: 1.2em;
    overflow: hidden;
    font-family: var(--font-headings);
    font-size: calc(26 * var(--v));
    line-height: 1.2;
    font-weight: 800;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .table .row {
    box-sizing: border-box;
    height: calc((var(--row) - var(--gap)) * var(--v));
    padding: 0 calc(var(--pad) * var(--v));
    font-size: calc(0.44 * var(--row) * var(--v));
  }

  .table .row.head {
    height: auto;
    font-size: calc(16 * var(--v));
  }

  .part {
    font-variant-numeric: tabular-nums;
  }

  .pos {
    font-size: 1.15em;
  }

  .gained {
    color: var(--muted);
  }

  .total {
    font-weight: 800;
  }

  /* Taller than wide (a phone): the parts stack, and the names have the
     sections' room. */
  @media (orientation: portrait) {
    .facts {
      flex-direction: column;
      gap: calc(8 * var(--v));
    }

    .fact {
      flex: none;
      flex-direction: row;
      align-items: center;
      gap: calc(16 * var(--v));
      padding-block: calc(4 * var(--v));
    }

    .fact .label {
      flex: 0 0 calc(190 * var(--v));
    }

    .who {
      flex: 1;
      min-width: 0;
      font-size: calc(30 * var(--v));
    }

    .table .row {
      font-size: calc(26 * var(--v));
    }

    .table {
      flex: none;
      --row: 52;
    }

    .parted {
      --columns: minmax(calc((60 + var(--edge)) * var(--v)), max-content) minmax(0, 1fr) max-content;
    }

    .part {
      display: none;
    }
  }
</style>
