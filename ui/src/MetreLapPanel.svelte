<script lang="ts">
  // Race control enters the metre laps once the time of a race (or heat)
  // ending with them ran out: for each lane with a driver how far its car
  // got on the last lap, in marks. Only then is the race or heat over.
  import Check from '@lucide/svelte/icons/check';
  import HelpTip from './HelpTip.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { laneName } from './lib/lanes';
  import { metreLapLanes, metreLapMarks } from './lib/metreLaps';
  import type { ClientMessage, Snapshot } from './lib/protocol';

  let {
    snapshot,
    send,
    t,
  }: {
    snapshot: Snapshot;
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const id = $props.id();

  /** A lane as the fields name it: the lane, with its driver if any. */
  function label(lane: number): string {
    const driver = snapshot.track.lanes[lane]?.driver;
    const named = laneName(snapshot.track.lanes, lane, t);
    return driver ? `${named} · ${driver.name}` : named;
  }

  const lanes = $derived(metreLapLanes(snapshot.track.lanes));
  /** The fields by track lane, as typed. */
  let fields = $state<string[]>([]);
  const marks = $derived(metreLapMarks(fields, snapshot.track.lanes.length));

  function confirm(event: SubmitEvent) {
    event.preventDefault();
    if (marks === null) return;
    send({ type: 'enter_metre_laps', marks });
  }
</script>

<section class="metre-laps" aria-labelledby="{id}-title">
  <h2 class="section-head" id="{id}-title">
    {t('metre_lap.title')}<HelpTip {t} text={t('metre_lap.hint')} />
  </h2>
  <p class="hint">{t('metre_lap.enter')}</p>
  <form class="make" onsubmit={confirm}>
    {#each lanes as lane (lane)}
      <label>
        <span>{label(lane)}</span>
        <input
          class="number"
          type="text"
          inputmode="numeric"
          placeholder="0"
          aria-label="{t('metre_lap.field')} – {label(lane)}"
          aria-invalid={metreLapMarks([fields[lane] ?? ''], 1) === null || undefined}
          bind:value={fields[lane]}
        />
      </label>
    {/each}
    <button class="primary" disabled={marks === null}>
      <Check />{t('metre_lap.confirm')}
    </button>
  </form>
  {#if marks === null}
    <p class="error" role="alert">{t('metre_lap.invalid')}</p>
  {/if}
</section>

<style>
  .metre-laps {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .make {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 10px;
  }

  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  label > span {
    font-size: var(--text-sm);
    color: var(--muted);
  }

  .number {
    width: 6em;
  }
</style>
