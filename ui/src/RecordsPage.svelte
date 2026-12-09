<script lang="ts">
  // The lap records, for everyone: per track profile the track record and
  // the best lap of each driver, car and lane, the best time of each
  // sector of each lane and the highest top speed of each driver, each
  // with the run it was driven in. The service works them out from the
  // saved results.
  import DataTable from './DataTable.svelte';
  import { analysisUrl } from './lib/analysis';
  import { apiErrorText, type Api, type RecordLap, type TrackRecords } from './lib/api';
  import { formatLapTime } from './lib/format';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import {
    listsLaps,
    recordName,
    recordRows,
    shownLists,
    shownTrack,
    type RecordList,
    type RecordRow,
  } from './lib/records';
  import { formatSeconds, formatWhen, resultTitle } from './lib/results';
  import type { Column } from './lib/table';
  import { speedOf } from './lib/timing';
  import { formatSpeed } from './lib/views/speed';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** The track profile chosen in race control, shown first. */
    chosenTrack: string | null;
  }

  let { api, t, language, chosenTrack }: Props = $props();

  let records = $state<TrackRecords[]>([]);
  let loaded = $state(false);
  let error = $state<string | null>(null);
  /** The track picked here; `null`: the one race control chose. */
  let asked = $state<string | null>(null);
  let list = $state<RecordList>('drivers');

  $effect(() => {
    api.records().then(
      (reply) => {
        records = reply;
        loaded = true;
      },
      (reason: unknown) => {
        error = apiErrorText(reason, t);
        loaded = true;
      },
    );
  });

  const track = $derived(shownTrack(records, asked, chosenTrack));
  const lists = $derived(track === null ? [] : shownLists(track));
  // Another track may not have the list shown.
  $effect(() => {
    if (lists.length > 0 && !lists.includes(list)) list = 'drivers';
  });
  const speedText = (lap: RecordLap) =>
    lap.speed_m_s === undefined ? '–' : formatSpeed(speedOf(lap.speed_m_s, lap.scale));
  const rows = $derived(track === null ? [] : recordRows(track, list));
  const ms = (seconds: number) => Math.round(seconds * 1_000);

  const columns = $derived<Column<RecordRow>[]>([
    { id: 'position', label: t('column.position'), sort: (row) => row.position, numeric: true },
    {
      id: 'name',
      label: t(`records.column.${list}`),
      sort: (row) => recordName(row.lap, list, t),
    },
    list === 'top_speeds'
      ? {
          id: 'speed',
          label: t('records.column.speed'),
          sort: (row) => row.lap.speed_m_s ?? 0,
          numeric: true,
        }
      : {
          id: 'time',
          label: t(list === 'sectors' ? 'records.column.sector_time' : 'records.column.time'),
          sort: (row) => row.lap.time_s,
          numeric: true,
        },
    ...(listsLaps(list)
      ? [
          {
            id: 'gap',
            label: t('column.gap'),
            sort: (row: RecordRow) => row.gap_s ?? 0,
            numeric: true,
          },
        ]
      : []),
    {
      id: 'with',
      label: t(list === 'cars' ? 'records.column.driver' : 'records.column.car'),
      sort: (row) => (list === 'cars' ? row.lap.driver?.name : row.lap.car?.name) ?? null,
    },
    ...(list === 'lanes' || list === 'sectors'
      ? []
      : [
          {
            id: 'lane',
            label: t('column.lane'),
            sort: (row: RecordRow) => row.lap.lane,
            numeric: true,
          },
        ]),
    {
      id: 'run',
      label: t('records.column.run'),
      sort: (row) => row.lap.started_at,
      text: (row) => `${resultTitle(row.lap, t)} ${formatWhen(row.lap.started_at, language)}`,
    },
  ]);

  /** Moves between tabs with the arrow keys, as tab lists do. */
  function tabKey(event: KeyboardEvent) {
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;
    if (step === 0) return;
    event.preventDefault();
    list = lists[(lists.indexOf(list) + step + lists.length) % lists.length];
    document.getElementById(`records-tab-${list}`)?.focus();
  }
</script>

<section class="records">
  <div class="head">
    <h2>{t('records.title')}</h2>
    {#if records.length > 1 && track !== null}
      <label>
        <span>{t('results.track')}</span>
        <select value={track.track.id} onchange={(event) => (asked = event.currentTarget.value)}>
          {#each records as entry (entry.track.id)}
            <option value={entry.track.id}>{entry.track.name}</option>
          {/each}
        </select>
      </label>
    {/if}
  </div>

  {#if error !== null}
    <p class="error">{error}</p>
  {:else if loaded && track === null}
    <p class="muted">{t('records.empty')}</p>
  {:else if track !== null}
    {@const fastest = track.fastest}
    <p class="record">
      <span class="label">{t('records.track_record', { track: track.track.name })}</span>
      <strong class="time">{formatLapTime(ms(fastest.time_s))}</strong>
      <span>
        {[
          fastest.driver?.name,
          fastest.car?.name,
          fastest.lane === null ? null : t('lane.name', { number: fastest.lane }),
          formatWhen(fastest.started_at, language),
        ]
          .filter(Boolean)
          .join(' · ')}
      </span>
      <a href={analysisUrl(fastest.result)}>{t('records.open_run')}</a>
    </p>

    <div
      class="tabs"
      role="tablist"
      aria-label={t('records.lists')}
      tabindex="-1"
      onkeydown={tabKey}
    >
      {#each lists as item (item)}
        <button
          type="button"
          role="tab"
          id={`records-tab-${item}`}
          aria-selected={list === item}
          aria-controls="records-tab-panel"
          tabindex={list === item ? 0 : -1}
          onclick={() => (list = item)}
        >
          {t(`records.tab.${item}`)}
        </button>
      {/each}
    </div>

    <div id="records-tab-panel" role="tabpanel" aria-labelledby={`records-tab-${list}`}>
      {#key list}
        <DataTable
          {rows}
          {columns}
          key={(row) => `${row.lap.result}-${row.position}`}
          {t}
          label={t(`records.tab.${list}`)}
          empty={t('records.empty')}
        >
          {#snippet cell(row, column)}
            {#if column.id === 'position'}
              {row.position}
            {:else if column.id === 'name'}
              {recordName(row.lap, list, t)}
            {:else if column.id === 'time'}
              <span class:best={row.gap_s === null && listsLaps(list)}>
                {formatLapTime(ms(row.lap.time_s))}
              </span>
            {:else if column.id === 'speed'}
              <span class:best={row.position === 1}>{speedText(row.lap)}</span>
            {:else if column.id === 'gap'}
              {row.gap_s === null ? '' : `+${formatSeconds(row.gap_s)}`}
            {:else if column.id === 'with'}
              {(list === 'cars' ? row.lap.driver?.name : row.lap.car?.name) ?? ''}
            {:else if column.id === 'lane'}
              {row.lap.lane ?? ''}
            {:else if column.id === 'run'}
              <a href={analysisUrl(row.lap.result)}>{resultTitle(row.lap, t)}</a>
              <span class="muted">
                · {formatWhen(row.lap.started_at, language)} · {t('records.lap', {
                  lap: row.lap.lap,
                })}
              </span>
            {/if}
          {/snippet}
        </DataTable>
      {/key}
    </div>
  {/if}
</section>

<style>
  .records {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    justify-content: space-between;
    gap: 1rem;
  }

  h2 {
    margin: 0;
  }

  .head label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--muted);
    font-size: 15px;
    font-weight: 600;
  }

  .record {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.5rem 1rem;
    margin: 0;
    padding: 12px 16px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface);
  }

  .record .label {
    color: var(--muted);
    font-weight: 600;
  }

  .record .time {
    color: var(--fastest);
    font-size: 1.6em;
    font-variant-numeric: tabular-nums;
  }

  .best {
    color: var(--fastest);
    font-weight: 600;
  }

  .tabs {
    display: flex;
    gap: 4px;
    border-bottom: 1px solid var(--border);
  }

  .tabs button {
    margin-bottom: -1px;
    border: 1px solid transparent;
    border-radius: 6px 6px 0 0;
    background: none;
    color: var(--muted);
  }

  .tabs button[aria-selected='true'] {
    border-color: var(--border);
    border-bottom-color: var(--bg);
    background: var(--bg);
    color: var(--fg);
    font-weight: 600;
  }
</style>
