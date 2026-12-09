<script lang="ts">
  // Race control's lap corrections for the run under way or just over:
  // split a lap the sensor missed a pass in, strike one, change a lap time
  // or add and take off laps; take the latest of a driver back. In a race
  // in heats, a correction goes to the heat on show.
  import {
    CORRECTION_KINDS,
    correctionFromInput,
    correctionsOfHeat,
    correctionText,
    revocableCorrections,
    type CorrectionKind,
  } from './lib/corrections';
  import { formatLapTime } from './lib/format';
  import type { MessageKey, Params } from './lib/i18n';
  import type { ClientMessage, Snapshot } from './lib/protocol';
  import PencilLine from '@lucide/svelte/icons/pencil-line';
  import Undo2 from '@lucide/svelte/icons/undo-2';

  let {
    snapshot,
    name,
    send,
    t,
  }: {
    snapshot: Snapshot;
    /** What the standings call row `row`: its driver, else the lane. */
    name: (row: number) => string;
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  /** The rows of the standings, in their order. */
  const rows = $derived(snapshot.standings.map((standing) => standing.lane));
  /** The heat corrections go to: the one on show. */
  const heat = $derived(
    snapshot.meeting === null ? null : (snapshot.meeting.current_heat ?? lastDrivenHeat()),
  );

  function lastDrivenHeat(): number | null {
    const heats = snapshot.meeting?.heats ?? [];
    for (let index = heats.length - 1; index >= 0; index--) if (heats[index].driven) return index;
    return null;
  }

  let row = $state<number | null>(null);
  let kind = $state<CorrectionKind>('split_lap');
  let lap = $state(1);
  let value = $state(1);

  $effect(() => {
    if (row === null || !rows.includes(row)) row = rows[0] ?? null;
  });

  const standing = $derived(snapshot.standings.find((s) => s.lane === row) ?? null);
  const correction = $derived(correctionFromInput(kind, lap, value));
  const made = $derived(correctionsOfHeat(snapshot.corrections, heat));
  const revocable = $derived(revocableCorrections(made));

  function correct(event: SubmitEvent) {
    event.preventDefault();
    if (row === null || correction === null) return;
    send({ type: 'correct', lane: row, ...(heat === null ? {} : { heat }), correction });
  }

  function revoke(id: number, of: number | null) {
    if (!window.confirm(t('corrections.confirm_revoke'))) return;
    send({ type: 'revoke_correction', id, ...(of === null ? {} : { heat: of }) });
  }
</script>

<section class="corrections" aria-labelledby="corrections-title">
  <h2 id="corrections-title">
    {heat === null ? t('corrections.title') : t('corrections.title_heat', { heat: heat + 1 })}
  </h2>
  <form class="make" onsubmit={correct}>
    <label>
      <span>{t('corrections.driver')}</span>
      <select bind:value={row}>
        {#each rows as r (r)}
          <option value={r}>{name(r)}</option>
        {/each}
      </select>
    </label>
    <label>
      <span>{t('corrections.kind')}</span>
      <select bind:value={kind}>
        {#each CORRECTION_KINDS as k (k)}
          <option value={k}>{t(`corrections.kind.${k}`)}</option>
        {/each}
      </select>
    </label>
    {#if kind !== 'adjust_laps'}
      <label>
        <span>{t('corrections.lap')}</span>
        <input class="number" type="number" min="1" step="1" bind:value={lap} />
      </label>
    {/if}
    {#if kind === 'set_lap_time'}
      <label>
        <span>{t('corrections.seconds')}</span>
        <input class="number" type="number" min="0.001" step="0.001" bind:value />
      </label>
    {:else if kind === 'adjust_laps'}
      <label>
        <span>{t('corrections.laps')}</span>
        <input class="number" type="number" step="1" bind:value />
      </label>
    {/if}
    <button class="primary" disabled={row === null || correction === null}>
      <PencilLine />{t('corrections.correct')}
    </button>
  </form>
  {#if standing !== null && standing.recent_laps_ms.length > 0}
    <p class="hint">
      {t('corrections.recent', {
        laps: standing.recent_laps_ms.map((ms) => formatLapTime(ms)).join(' · '),
      })}
    </p>
  {/if}
  <p class="hint">{t('corrections.hint')}</p>

  {#if made.length > 0}
    <ul class="made">
      {#each made as entry (entry.id)}
        <li class:revoked={entry.revoked}>
          <span class="who">{name(entry.lane)}</span>
          <span class="what">{correctionText(entry.correction, t)}</span>
          {#if entry.revoked}
            <span class="meta">{t('corrections.revoked')}</span>
          {:else if revocable.has(entry.id)}
            <button type="button" onclick={() => revoke(entry.id, entry.heat)}>
              <Undo2 />{t('corrections.revoke')}
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .corrections {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  h2 {
    margin: 8px 0 0;
    font-size: 15px;
    color: var(--muted);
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
    font-size: 13px;
    color: var(--muted);
  }

  .number {
    width: 6em;
  }

  .hint {
    margin: 0;
    font-size: 13px;
    color: var(--muted);
  }

  .made {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .made li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-radius: 8px;
    background: var(--surface);
    border: 1px solid var(--border);
  }

  .who {
    font-weight: 700;
  }

  .meta {
    color: var(--muted);
    font-size: 13px;
  }

  .made li button {
    margin-left: auto;
  }

  .revoked .what {
    text-decoration: line-through;
    color: var(--muted);
  }
</style>
