<script lang="ts">
  // Race control's setup of a run without heats: a row per lane with its
  // driver or team, car, start gap (pursuit race), whether it is ready and
  // the button that adds drivers; below them those of the list who have no
  // lane, and the line that adds to the list. Without the drivers and cars to choose
  // from (nobody logged in, or not loaded) the rows only tell who drives.
  // While a practice is driven the same list changes who has a lane: who
  // waits has a button per lane, and a driver on a lane one to leave it.
  import { tick } from 'svelte';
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
  import { releaseFocus } from './lib/shortcuts';

  let {
    snapshot,
    field,
    roster,
    enter,
    resync,
    canMark,
    driving = false,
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
    /** A practice is under way. */
    driving?: boolean;
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const rows = $derived(laneRows(snapshot, t));
  /** The columns shown only when some lane has something in them. */
  const withGaps = $derived(rows.some((row) => row.gap !== null));
  const withReady = $derived(rows.some((row) => row.ready !== null));
  const waiting = $derived(waitingOf(field));
  const free = $derived(freeLane(field, rows.length));
  const holder = (lane: number) => field.find((entrant) => entrant.lane === lane);

  function laneButton(entrant: FieldEntry, { lane, name }: { lane: number; name: string }) {
    const there = holder(lane);
    const who = { name: entrantName(entrant), lane: name };
    return there
      ? t('field.relieve', { ...who, other: entrantName(there) })
      : t('field.to_lane', who);
  }

  let section: HTMLElement;
  /** Who was sent to a lane, or off it, by a button that goes with it. */
  let moving: { driver: number; lane: number | null; from: number | null } | null = null;

  /** The button pressed last was clicked, and gave the focus up. */
  let released = false;

  /** During a practice the next space bar pauses after a click on a button
   * that moves, removes or adds someone, and does not press it again. */
  function press(event: MouseEvent) {
    const button = (event.target as Element).closest('.row-actions, .field-add .buttons');
    released = driving && button !== null && releaseFocus(event);
  }

  function place(entrant: FieldEntry, lane: number | null) {
    const driver = entrant.driver.id;
    moving = released ? null : { driver, lane, from: entrant.lane ?? null };
    send({ type: 'place_entrant', driver, lane });
  }

  // Pressed by the keyboard, the button is gone then: the focus goes to the
  // one that undoes it, or the next press of the space bar would pause the
  // practice.
  $effect(() => {
    const now = field.find((entrant) => entrant.driver.id === moving?.driver);
    if (!moving || now?.lane !== moving.lane) return;
    const { driver, lane, from } = moving;
    // The rows of the lanes may come after the list; a free lane has no
    // button until then.
    if (lane !== null && !rows.some((row) => row.lane === lane && row.entry.driver)) return;
    moving = null;
    void tick().then(() => {
      if (document.activeElement !== document.body) return;
      const button =
        lane === null
          ? `[data-driver="${driver}"] [data-to="${from}"]`
          : `[data-lane="${lane}"] .row-actions button`;
      section.querySelector<HTMLElement>(button)?.focus({ preventScroll: true });
    });
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<section class="panel wide" bind:this={section} onclickcapture={press}>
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
            {driving}
            onplace={place}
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
        <HelpTip
          {t}
          topic={t('field.waiting')}
          text={t(driving ? 'field.driving_hint' : 'field.waiting_hint')}
        />
      {/if}
    </div>
    <div
      class="table-frame setup-table entrants"
      class:driving
      style:--shown={Math.min(rows.length, 4)}
    >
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
                {#if driving}
                  {#each rows as row (row.lane)}
                    {@const label = laneButton(entrant, row)}
                    <button
                      type="button"
                      class="to-lane"
                      class:primary={!holder(row.lane)}
                      data-to={row.lane}
                      title={label}
                      aria-label={label}
                      onclick={() => place(entrant, row.lane)}
                    >
                      <ArrowUpToLine aria-hidden="true" />{row.lane + 1}
                    </button>
                  {/each}
                {:else if free !== null}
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
    <FieldAdd {field} {roster} {enter} {driving} {send} {t} />
    {#if roster.drivers.length === 0}
      <p class="muted">{t('setup.no_drivers_yet')}</p>
    {/if}
  {/if}
</section>

<style>
  /* A button per lane, up to four in a line. */
  .driving :global(.row-actions) {
    flex-wrap: wrap;
    min-width: calc(var(--shown) * 60px + 42px);
  }

  @container setup-table (width < 560px) {
    .driving :global(.row-actions) {
      min-width: 0;
    }
  }

  .to-lane {
    font-variant-numeric: tabular-nums;
  }
</style>
