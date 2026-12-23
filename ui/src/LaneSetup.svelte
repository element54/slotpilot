<script lang="ts">
  // Race control's setup of a run without heats: a row per lane with its
  // driver or team, car, start gap (pursuit race), whether it is ready and
  // the button that adds drivers. Without the drivers and cars to choose
  // from (nobody logged in, or not loaded) the rows only tell who drives.
  import HelpTip from './HelpTip.svelte';
  import LaneAssign from './LaneAssign.svelte';
  import ReadyCount from './ReadyCount.svelte';
  import type { Car, Driver, Team } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { laneRows } from './lib/laneRows';
  import type { ClientMessage, Snapshot } from './lib/protocol';

  let {
    snapshot,
    roster,
    enter,
    resync,
    canMark,
    send,
    t,
  }: {
    snapshot: Snapshot;
    /** What to choose from; `null` for who may not, or until it is loaded. */
    roster: { drivers: Driver[]; teams: Team[]; cars: Car[] } | null;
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
</script>

<section class="panel wide">
  <div class="panel-head">
    <h2>{t('setup.lanes')}</h2>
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
          <LaneAssign {row} {roster} {withGaps} {withReady} {canMark} {enter} {resync} {send} {t} />
        {/each}
      </tbody>
    </table>
  </div>
  {#if roster?.drivers.length === 0}
    <p class="muted">{t('setup.no_drivers_yet')}</p>
  {/if}
</section>
