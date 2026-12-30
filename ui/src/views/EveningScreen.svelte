<script lang="ts">
  // The plan of a race evening over a whole display between its sections
  // (in setup): what the start a click away begins, large, who drives on
  // which lane, and beside it the sections with where they stand. It says so
  // where race control set up something else than the section next, or
  // another track than the race day's.
  // In the look of the winner screen (`ResultFrame.svelte`).
  import type { Snippet } from 'svelte';
  import { planOf, setUpText } from '../lib/evening';
  import { eveningCaption, eveningName, otherTrack } from '../lib/raceDay';
  import type { MessageKey, Params } from '../lib/i18n';
  import type { FieldEntry, Snapshot } from '../lib/protocol';
  import { nextDrivers, planShown } from '../lib/views/nextDrivers';
  import DriverName from './DriverName.svelte';
  import NextSeats from './NextSeats.svelte';
  import ResultFrame from './ResultFrame.svelte';

  interface Props {
    snapshot: Snapshot;
    /** The list of drivers, with and without a lane. */
    field: readonly FieldEntry[];
    /** Names a track profile. */
    trackName: (id: string) => string;
    vintage?: boolean;
    /** Where the track's logo is served; `null`: none is shown. */
    trackLogo?: string | null;
    /** Whether the display shows its logo. */
    showLogo?: boolean;
    /** What stands at the bottom: race control's buttons. */
    footer?: Snippet;
    t: (key: MessageKey, params?: Params) => string;
  }

  let {
    snapshot,
    field,
    trackName,
    vintage = false,
    trackLogo = null,
    showLogo = true,
    footer,
    t,
  }: Props = $props();

  /** How many sections of the plan and how many of those waiting show. */
  const PLAN_ROWS = 7;
  const WAITING_ROWS = 10;

  const evening = $derived(snapshot.evening!);
  const plan = $derived(planOf(evening, t));
  const setUp = $derived(setUpText(snapshot, t));
  const notices = $derived(
    [setUp.beside, otherTrack(snapshot, trackName, t)].filter((notice) => notice !== null),
  );
  const steps = $derived(planShown(plan, PLAN_ROWS));
  const next = $derived(nextDrivers(snapshot, field, t));
  /** The height of a lane's line, in pixels of the draft. */
  const row = $derived(Math.min(112, (540 - 34 * notices.length) / Math.max(1, next.seats.length)));
  const waiting = $derived(next.waiting.slice(0, WAITING_ROWS));
  const unnamed = $derived(next.waiting.length - waiting.length);
</script>

<ResultFrame
  heading={eveningName(evening, t)}
  session={eveningCaption(evening, t)}
  badge={t('status.setup')}
  {vintage}
  {trackLogo}
  {showLogo}
  trackName={snapshot.track.name}
  {footer}
>
  <div class="setup">
    <p class="next">{setUp.next}</p>
    {#each notices as notice (notice)}<p class="beside" role="status">{notice}</p>{/each}
  </div>
  <div class="split">
    <section class="drivers">
      {#if next.title}<h2>{next.title}</h2>{/if}
      {#if next.order}<p class="order">{next.order}</p>{/if}
      <NextSeats seats={next.seats} lanes={snapshot.track.lanes} {row} {t} />
    </section>

    <div class="side">
      {#if next.later}
        <section>
          <h3>{next.later.title}</h3>
          <NextSeats seats={next.later.seats} lanes={snapshot.track.lanes} row={52} small={2} {t} />
        </section>
      {/if}
      {#if waiting.length > 0}
        <section>
          <h3>{t('field.waiting')}</h3>
          <ul class="waiting">
            {#each waiting as name, index (index)}
              <li><DriverName {name} lines={1} /></li>
            {/each}
          </ul>
          {#if unnamed > 0}<p class="more">{t('winner.more', { count: unnamed })}</p>{/if}
        </section>
      {/if}
      <section>
        <h3>{t('evening.plan')}</h3>
        <ol class="plan">
          {#each steps as step (step.index)}
            <li class:upcoming={step.next} class:done={step.status === 'done'}>
              <span class="name">{step.title}</span>
              <span class="status">{t(`evening.status.${step.status}`)}</span>
            </li>
          {/each}
        </ol>
      </section>
    </div>
  </div>
</ResultFrame>

<style>
  .setup {
    flex: none;
    min-width: 0;
  }

  .beside {
    margin: 0;
    font-size: calc(26 * var(--v));
    line-height: 1.3;
    font-weight: 600;
  }

  .next {
    margin: 0;
    font-size: calc(46 * var(--v));
    line-height: 1.2;
    font-weight: 800;
    color: var(--gold);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .drivers {
    flex: 1 1 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: calc(12 * var(--v));
  }

  .side {
    flex: 0 0 calc(500 * var(--v));
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: calc(24 * var(--v));
  }

  h2,
  h3 {
    margin: 0;
    font-family: var(--font-headings);
    font-size: calc(34 * var(--v));
    line-height: 1.2;
    font-weight: 800;
  }

  h3 {
    margin-bottom: calc(8 * var(--v));
    font-size: calc(24 * var(--v));
  }

  .order,
  .more {
    margin: 0;
    font-size: calc(24 * var(--v));
    line-height: 1.2;
    color: var(--muted);
  }

  .more {
    font-size: calc(20 * var(--v));
  }

  .waiting,
  .plan {
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: calc(24 * var(--v));
  }

  .waiting {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: calc(4 * var(--v)) calc(16 * var(--v));
  }

  .plan {
    display: flex;
    flex-direction: column;
    gap: calc(8 * var(--v));
  }

  .plan li {
    display: flex;
    justify-content: space-between;
    gap: calc(16 * var(--v));
    align-items: baseline;
  }

  .plan li.done {
    color: var(--muted);
  }

  .plan li.upcoming .name {
    font-weight: 800;
    color: var(--accent);
  }

  .plan .name {
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .status {
    flex: none;
    font-size: 0.75em;
    color: var(--muted);
  }

  /* Taller than wide (a phone): the parts stack. */
  @media (orientation: portrait) {
    .drivers,
    .side {
      flex: none;
    }

    /* On two lines where one is too short. */
    .next {
      display: -webkit-box;
      -webkit-box-orient: vertical;
      -webkit-line-clamp: 2;
      line-clamp: 2;
      font-size: calc(38 * var(--v));
      white-space: normal;
    }
  }
</style>
