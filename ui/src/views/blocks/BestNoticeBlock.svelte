<script lang="ts">
  // The block `best-notice`: a new track record, fastest lap or (if wished)
  // personal best, large, for ten seconds after the race event came
  // (`heard`, the view's `onAnnouncement`; lib/blocks/bestNotice.ts); in
  // between, if wished, the fastest lap of the run muted, as the foot of
  // the TV big screen tells it.
  import { untrack } from 'svelte';
  import { formatLapTime } from '../../lib/format';
  import type { FormValues } from '../../lib/form/described';
  import {
    heardNotice,
    NOTICE_SHOWN_MS,
    noticeCaption,
    noticeShows,
    type Notice,
  } from '../../lib/blocks/bestNotice';
  import { isOn } from '../../lib/blocks/settings';
  import type { ViewAnnouncement } from '../../lib/views/viewApi';
  import { laneViewName } from '../../lib/views/names';
  import type { ViewProps } from '../../lib/views/props';
  import { fastestLap } from '../../lib/views/standings';
  import DriverName from '../DriverName.svelte';
  import BlockBox from './BlockBox.svelte';

  let {
    snapshot,
    options,
    heard,
    t,
  }: Pick<ViewProps, 'snapshot' | 't'> & {
    options: Readonly<FormValues>;
    /** Calls the listener with every race event the view hears; returns
     * the function that stops it. */
    heard: (listener: (announcement: ViewAnnouncement) => void) => () => void;
  } = $props();

  let notice = $state<Notice | null>(null);
  let now = $state(performance.now());
  $effect(() =>
    heard((announcement) => {
      const at = performance.now();
      notice = heardNotice(
        untrack(() => notice),
        announcement.event,
        at,
        untrack(() => options),
      );
      now = at;
    }),
  );
  // Looks again once the notice is over.
  $effect(() => {
    if (notice === null) return;
    const timer = setTimeout(
      () => (now = performance.now()),
      Math.max(0, notice.at + NOTICE_SHOWN_MS - performance.now()),
    );
    return () => clearTimeout(timer);
  });

  const shown = $derived(noticeShows(notice, now) ? notice : null);
  const fastest = $derived(isOn(options, 'fastest') ? fastestLap(snapshot.standings) : null);
  const line = $derived(
    shown
      ? { kind: shown.kind, lane: shown.lane, ms: shown.ms }
      : fastest
        ? { kind: null, lane: fastest.lane, ms: fastest.ms }
        : null,
  );
</script>

<BlockBox>
  {#if line}
    <div class="notice" class:quiet={line.kind === null} data-kind={line.kind}>
      <div class="caption">{t(line.kind ? noticeCaption[line.kind] : 'view.fastest_lap')}</div>
      <div class="name">
        <DriverName name={laneViewName(snapshot, line.lane, t)} lines={1} />
      </div>
      <div class="time mono">{formatLapTime(line.ms)}</div>
    </div>
  {/if}
</BlockBox>

<style>
  .notice {
    display: flex;
    flex-direction: column;
    gap: min(4cqh, calc(8 * var(--v)));
    min-width: 0;
  }

  .name {
    min-width: 0;
    font-size: min(22cqh, 9cqw, calc(40 * var(--v)));
    font-weight: 700;
  }

  .time {
    font-size: min(34cqh, 15cqw);
    font-weight: 700;
    line-height: 1.1;
    white-space: nowrap;
  }

  [data-kind='track_record'] .caption,
  [data-kind='track_record'] .time {
    color: var(--gold);
  }

  [data-kind='fastest_lap'] .caption,
  [data-kind='fastest_lap'] .time {
    color: var(--fastest);
  }

  [data-kind='personal_best'] .caption,
  [data-kind='personal_best'] .time {
    color: var(--personal-best);
  }

  .quiet .time {
    color: var(--muted);
  }
</style>
