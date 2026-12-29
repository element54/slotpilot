<script lang="ts">
  // Race control's setup of a run without heats: a row per lane with its
  // driver or team, car, start gap (pursuit race), whether it is ready and
  // the button that adds drivers; below them those of the list who have no
  // lane, and the line that adds to the list. Without the drivers and cars to choose
  // from (nobody logged in, or not loaded) the rows only tell who drives.
  import ArrowUpToLine from '@lucide/svelte/icons/arrow-up-to-line';
  import EntrantRow from './EntrantRow.svelte';
  import FieldAdd from './FieldAdd.svelte';
  import HelpTip from './HelpTip.svelte';
  import IconButton from './IconButton.svelte';
  import LaneAssign from './LaneAssign.svelte';
  import ReadyCount from './ReadyCount.svelte';
  import { freeLane, waitingOf, type Roster } from './lib/field';
  import type { MessageKey, Params } from './lib/i18n';
  import { laneRows } from './lib/laneRows';
  import { entrantName } from './lib/meeting';
  import type { ClientMessage, FieldEntry, Snapshot } from './lib/protocol';

  let {
    snapshot,
    field,
    roster,
    enter,
    resync,
    canMark,
    send,
    t,
  }: {
    snapshot: Snapshot;
    /** The list of drivers, with and without a lane. */
    field: FieldEntry[];
    /** What to choose from; `null` for who may not, or until it is loaded. */
    roster: Roster | null;
    /** Makes a guest of a name typed and answers the driver's id
     * (RaceSetup.svelte). */
    enter: (name: string, taken: readonly number[]) => Promise<number | null>;
    /** Changes when a choice sent may not have been taken. */
    resync: unknown;
    /** Race control may mark lanes ready or not ready. */
    canMark: boolean;
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const rows = $derived(laneRows(snapshot, t));
  /** The columns shown only when some lane has something in them. */
  const withGaps = $derived(rows.some((row) => row.gap !== null));
  const withReady = $derived(rows.some((row) => row.ready !== null));
  const waiting = $derived(waitingOf(field));
  const free = $derived(freeLane(field, rows.length));
</script>

<section class="panel wide">
  <div class="panel-head">
    <h2>
      {t('setup.lanes')}
      {#if field.length > 0}<span class="muted">{field.length}</span>{/if}
    </h2>
    {#if withGaps}
      <span class="with-help muted">
        {t('pursuit.preview')}
        <HelpTip {t} topic={t('pursuit.preview')} text={t('pursuit.preview_hint')} />
      </span>
    {/if}
    <ReadyCount ready={snapshot.ready} {t} />
  </div>
  <div class="table-frame setup-table">
    <table>
      <thead>
        <tr>
          <th>{t('column.lane')}</th>
          <th>{t('setup.driver')}</th>
          <th>{t('setup.car')}</th>
          {#if withGaps}<th class="gap">{t('results.start_gap')}</th>{/if}
          {#if withReady}<th>{t('ready.state')}</th>{/if}
          {#if roster}<th><span class="visually-hidden">{t('setup.team')}</span></th>{/if}
        </tr>
      </thead>
      <tbody>
        {#each rows as row (row.lane)}
          <LaneAssign
            {row}
            {field}
            {roster}
            {withGaps}
            {withReady}
            {canMark}
            {enter}
            {resync}
            {send}
            {t}
          />
        {/each}
      </tbody>
    </table>
  </div>
  {#if waiting.length > 0}
    <div class="with-help">
      <h3 class="subhead">{t('field.waiting')} <span class="muted">{waiting.length}</span></h3>
      {#if roster}
        <HelpTip {t} topic={t('field.waiting')} text={t('field.waiting_hint')} />
      {/if}
    </div>
    <div class="table-frame setup-table entrants">
      <table>
        <thead class="visually-hidden">
          <tr>
            <th>{t('column.position')}</th>
            <th>{t('setup.driver')}</th>
            <th>{t('setup.car')}</th>
            {#if roster}<th></th>{/if}
          </tr>
        </thead>
        <tbody>
          {#each waiting as entrant, index (entrant.driver.id)}
            <EntrantRow {entrant} place={index + 1} {field} {roster} {send} {t}>
              {#snippet actions()}
                {#if free !== null}
                  <IconButton
                    icon={ArrowUpToLine}
                    label={t('field.to_lane', {
                      name: entrantName(entrant),
                      lane: rows[free].name,
                    })}
                    onclick={() =>
                      send({ type: 'place_entrant', driver: entrant.driver.id, lane: free })}
                  />
                {/if}
              {/snippet}
            </EntrantRow>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  {#if roster}
    <FieldAdd {field} {roster} {enter} {send} {t} />
    {#if roster.drivers.length === 0}
      <p class="muted">{t('setup.no_drivers_yet')}</p>
    {/if}
  {/if}
</section>
