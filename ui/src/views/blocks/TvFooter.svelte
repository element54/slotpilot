<script lang="ts">
  // The foot of the TV big screen: the fastest lap, the newest race event
  // for a while, and the track's name. As the block `footer`, each part can
  // be switched off (lib/blocks/footer.ts); all show by default, as on the
  // TV big screen.
  import { untrack } from 'svelte';
  import { footerEvent, footerParts } from '../../lib/blocks/footer';
  import type { FormValues } from '../../lib/form/described';
  import { formatLapTime } from '../../lib/format';
  import { laneLabel } from '../../lib/lanes';
  import type { LogViewProps } from '../../lib/views/props';
  import type { LogEntry } from '../../lib/views/events';
  import { fastestLap } from '../../lib/views/standings';

  let {
    snapshot,
    log,
    options = {},
    t,
  }: Pick<LogViewProps, 'snapshot' | 'log' | 't'> & {
    /** The block's own settings: the parts shown. */
    options?: Readonly<FormValues>;
  } = $props();

  const parts = $derived(footerParts(options));
  const fastest = $derived(parts.fastest ? fastestLap(snapshot.standings) : null);

  /** The newest race event, shown for a while; not the one that was
   * newest already when the foot was mounted. */
  const EVENT_SHOWN_MS = 10_000;
  const seen = untrack(() => log[0]?.id ?? null);
  let latest = $state<LogEntry | null>(null);
  $effect(() => {
    const entry = footerEvent(log, seen);
    latest = entry;
    if (entry === null) return;
    const timer = setTimeout(() => (latest = null), EVENT_SHOWN_MS);
    return () => clearTimeout(timer);
  });
</script>

<footer>
  {#if fastest}
    <span>
      {t('view.fastest_lap')}:
      <b>
        {laneLabel(snapshot.track.lanes, fastest.lane, t)} · {formatLapTime(fastest.ms)} s
      </b>
    </span>
  {/if}
  {#if latest && parts.event}
    <span class="event">{latest.text}</span>
  {/if}
  {#if parts.track}<span class="track">{snapshot.track.name}</span>{/if}
</footer>

<style>
  footer {
    display: flex;
    gap: calc(32 * var(--v));
    min-height: calc(26 * var(--v));
    font-size: calc(20 * var(--v));
    color: var(--muted);
    background: var(--surface);
    border-radius: calc(12 * var(--v));
    padding: calc(14 * var(--v)) calc(24 * var(--v));
    white-space: nowrap;
    overflow: hidden;
  }

  footer b {
    color: var(--fg);
  }

  .event {
    color: var(--highlight);
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .track {
    margin-left: auto;
  }
</style>
