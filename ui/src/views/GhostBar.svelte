<script lang="ts">
  // The ghost of one driver in the driver views (cockpit, columns, phone):
  // a slim bar that fills in the time of the reference lap from the pass at
  // start/finish, ticks where the timing points lie on it, the driver's car
  // where it was last seen, and the gap of the latest pass, green ahead and
  // red behind, with what it drives against. Sized by the font-size around
  // it. Between snapshots the ghost runs on in the browser, for at most a
  // second. Logic in `../lib/views/ghost.ts`.
  import type { MessageKey, Params } from '../lib/i18n';
  import type { Snapshot } from '../lib/protocol';
  import { formatDelta } from '../lib/views/cockpit';
  import {
    chooseReference,
    GHOST_RUN_ON_MS,
    ghostState,
    referenceLaps,
    type GhostReference,
    type GhostSetup,
  } from '../lib/views/ghost';

  let {
    snapshot,
    lane,
    ghost,
    t,
  }: {
    snapshot: Snapshot;
    /** The standing's lane, counted from 0. */
    lane: number;
    ghost: GhostSetup;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const own = $derived(snapshot.standings.find((entry) => entry.lane === lane) ?? null);
  const reference = $derived(
    own ? chooseReference(ghost.source, referenceLaps(snapshot, own, ghost.laps)) : null,
  );
  /** The reference as it was before the last lap, which compares to it. */
  const before = $derived(
    own ? chooseReference(ghost.source, referenceLaps(snapshot, own, ghost.laps, true)) : null,
  );
  const running = $derived(
    snapshot.state === 'running' && (own?.lap_clock?.running_ms ?? null) !== null,
  );

  // When the lap under way was last told, and the time now, for the
  // ghost to run on between snapshots.
  let toldAt = $state(performance.now());
  let now = $state(performance.now());
  $effect(() => {
    void own?.lap_clock;
    toldAt = performance.now();
  });
  $effect(() => {
    if (!running) return;
    let frame = requestAnimationFrame(function tick(at) {
      now = at;
      frame = requestAnimationFrame(tick);
    });
    return () => cancelAnimationFrame(frame);
  });
  const since = $derived(running ? Math.min(GHOST_RUN_ON_MS, Math.max(0, now - toldAt)) : 0);
  const shown = $derived(own && reference ? ghostState(own, reference, before, since) : null);

  function against(reference: GhostReference): string {
    if (reference.source !== 'record') return t(`ghost.${reference.source}`);
    return reference.holder
      ? t('ghost.record', { name: reference.holder })
      : t('ghost.record_unnamed');
  }
</script>

<div class="ghost">
  <div class="head">
    <span class="against">{reference ? against(reference) : t('ghost.none')}</span>
    {#if shown?.gap}
      <span
        class="gap mono"
        class:ahead={shown.gap.ms < 0}
        class:behind={shown.gap.ms > 0}
        data-at={shown.gap.at}
      >
        <span class="where">
          {shown.gap.at === 'point'
            ? t('ghost.point', { point: shown.gap.point ?? 0 })
            : t(shown.gap.at === 'line' ? 'ghost.line' : 'ghost.late')}
        </span>
        {formatDelta(shown.gap.ms)}
      </span>
    {/if}
  </div>
  <div class="bar">
    {#if shown?.progress != null}
      <div class="fill" style:width="{shown.progress * 100}%"></div>
    {/if}
    {#each shown?.marks ?? [] as mark, index (index)}
      {#if mark !== null}
        <div class="mark" style:left="{mark * 100}%"></div>
      {/if}
    {/each}
    {#if shown?.driverAt != null}
      <div
        class="car"
        style:left="clamp(0px, calc({shown.driverAt * 100}% - 0.35em), calc(100% - 0.7em))"
      ></div>
    {/if}
  </div>
</div>

<style>
  .ghost {
    display: flex;
    flex-direction: column;
    gap: 0.3em;
    min-width: 0;
  }

  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 0.6em;
    min-width: 0;
  }

  .against {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted);
  }

  .gap {
    flex-shrink: 0;
    font-size: 1.4em;
    font-weight: 700;
    padding: 0 0.3em;
    border-radius: 0.25em;
    white-space: nowrap;
  }

  .where {
    font-size: 0.6em;
    font-weight: 600;
    color: var(--muted);
  }

  .gap.behind {
    color: var(--slower);
    background: color-mix(in srgb, var(--slower) 18%, transparent);
  }

  .gap.ahead {
    color: var(--personal-best);
    background: color-mix(in srgb, var(--personal-best) 18%, transparent);
  }

  .bar {
    position: relative;
    height: 0.7em;
    border-radius: 0.35em;
    background: var(--bg);
    overflow: hidden;
  }

  .fill {
    position: absolute;
    inset: 0 auto 0 0;
    background: color-mix(in srgb, var(--fg) 30%, transparent);
  }

  .mark {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    margin-left: -1px;
    background: var(--muted);
  }

  .car {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 0.7em;
    border-radius: 50%;
    background: var(--lane-color, var(--accent));
    box-shadow: 0 0 0 2px var(--surface);
  }
</style>
