<script lang="ts">
  // Race control enters the metre laps once the time of a race (or heat)
  // ending with them ran out: for each lane with a driver how far its car
  // got on the last lap, in marks. Only then is the race or heat over.
  import { withYear } from './lib/driverNames';
  import Check from '@lucide/svelte/icons/check';
  import HelpTip from './HelpTip.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { laneName } from './lib/lanes';
  import { metreLapLanes, metreLapMarks, metreLapProblem } from './lib/metreLaps';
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

  const lanes = $derived(metreLapLanes(snapshot.track.lanes));
  /** The fields by track lane, as typed. */
  let fields = $state<string[]>([]);
  const perLap = $derived(snapshot.track.marks_per_lap ?? null);
  const marks = $derived(metreLapMarks(fields, snapshot.track.lanes.length, perLap));
  const problems = $derived(lanes.map((lane) => metreLapProblem(fields[lane], perLap)));

  const named = (lane: number) => laneName(snapshot.track.lanes, lane, t);
  const driver = (lane: number) =>
    withYear(
      snapshot.track.lanes[lane]?.driver?.name ?? '',
      snapshot.track.lanes[lane]?.driver?.birth_year,
    );

  function confirm(event: SubmitEvent) {
    event.preventDefault();
    if (marks === null) return;
    send({ type: 'enter_metre_laps', marks });
  }
</script>

<section class="panel wide marked metre-laps" aria-labelledby="{id}-title">
  <div class="with-help">
    <h2 id="{id}-title">{t('metre_lap.title')}</h2>
    <HelpTip {t} topic={t('metre_lap.title')} text={t('metre_lap.hint')} />
  </div>
  <p class="hint">{t('metre_lap.enter')}</p>
  <form onsubmit={confirm}>
    {#each lanes as lane (lane)}
      <label style:--lane-color={snapshot.track.lanes[lane]?.color}>
        <span><strong>{named(lane)}</strong> {driver(lane)}</span>
        <input
          type="text"
          inputmode="numeric"
          placeholder="0"
          aria-label="{t('metre_lap.field')} – {named(lane)} · {driver(lane)}"
          aria-invalid={metreLapProblem(fields[lane], perLap) !== null || undefined}
          bind:value={fields[lane]}
        />
      </label>
    {/each}
    {#if problems.includes('invalid')}
      <p class="error" role="alert">{t('metre_lap.invalid')}</p>
    {/if}
    {#if perLap !== null && problems.includes('too_large')}
      <p class="error" role="alert">
        {t('metre_lap.too_large', { count: perLap, largest: perLap - 1 })}
      </p>
    {/if}
    <div class="buttons">
      <button class="primary" disabled={marks === null}>
        <Check />{t('metre_lap.confirm')}
      </button>
    </div>
  </form>
</section>

<style>
  h2 {
    font-size: var(--text-xl);
  }

  form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  label {
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding-left: 10px;
    border-left: 8px solid var(--lane-color);
    color: var(--text);
    font-weight: 400;
  }

  label > span {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  input {
    flex: none;
    box-sizing: border-box;
    width: 6em;
    text-align: right;
  }
</style>
