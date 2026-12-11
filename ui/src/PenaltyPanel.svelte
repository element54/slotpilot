<script lang="ts">
  // Race control's penalties for the run under way or just over: give one
  // to a driver from the race profile's catalog or entered freely, and take
  // one back. In a race in heats, a penalty goes to the heat on show.
  import { confirmDialog } from './lib/confirm';
  import type { MessageKey, Params } from './lib/i18n';
  import {
    penaltiesOfHeat,
    penaltyFromInput,
    penaltyKindsFor,
    penaltyText,
    type PenaltyKind,
  } from './lib/penalties';
  import type { ClientMessage, Penalty, Snapshot } from './lib/protocol';
  import Gavel from '@lucide/svelte/icons/gavel';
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

  const kinds = $derived(penaltyKindsFor(snapshot.kind));
  const catalog = $derived(
    snapshot.penalty_rules.catalog.filter((named) => kinds.includes(named.penalty.kind)),
  );
  /** The rows of the standings, in their order. */
  const rows = $derived(snapshot.standings.map((standing) => standing.lane));
  /** The heat penalties go to: the one on show. */
  const heat = $derived(
    snapshot.meeting === null ? null : (snapshot.meeting.current_heat ?? lastDrivenHeat()),
  );

  function lastDrivenHeat(): number | null {
    const heats = snapshot.meeting?.heats ?? [];
    for (let index = heats.length - 1; index >= 0; index--) if (heats[index].driven) return index;
    return null;
  }

  let row = $state<number | null>(null);
  let kind = $state<PenaltyKind>('time');
  let value = $state(5);
  let label = $state('');

  $effect(() => {
    if (row === null || !rows.includes(row)) row = rows[0] ?? null;
    if (!kinds.includes(kind)) kind = kinds[0] ?? 'disqualified';
  });

  const free = $derived(penaltyFromInput(kind, value));

  async function give(penalty: Penalty, named: string | null) {
    if (row === null) return;
    const who = name(row);
    if (
      penalty.kind === 'disqualified' &&
      !(await confirmDialog(t, t('penalties.confirm_disqualify', { name: who }), { danger: true }))
    )
      return;
    send({
      type: 'give_penalty',
      lane: row,
      ...(heat === null ? {} : { heat }),
      penalty,
      ...(named === null ? {} : { name: named }),
    });
  }

  function giveFree(event: SubmitEvent) {
    event.preventDefault();
    if (free === null) return;
    const named = label.trim();
    give(free, named === '' ? null : named);
    label = '';
  }

  async function revoke(id: number, of: number | null) {
    if (!(await confirmDialog(t, t('penalties.confirm_revoke')))) return;
    send({ type: 'revoke_penalty', id, ...(of === null ? {} : { heat: of }) });
  }

  /** The penalties of the run, newest first: of the heat on show in a race
   * in heats. */
  const given = $derived(penaltiesOfHeat(snapshot.penalties, heat));
</script>

{#if kinds.length > 0}
  <section class="penalties" aria-labelledby="penalties-title">
    <h2 id="penalties-title">
      {heat === null ? t('penalties.title') : t('penalties.title_heat', { heat: heat + 1 })}
    </h2>
    <div class="give">
      <label>
        <span>{t('penalties.driver')}</span>
        <select bind:value={row}>
          {#each rows as r (r)}
            <option value={r}>{name(r)}</option>
          {/each}
        </select>
      </label>
      {#if catalog.length > 0}
        <div class="catalog" role="group" aria-label={t('penalties.catalog')}>
          {#each catalog as named, index (index)}
            <button
              type="button"
              disabled={row === null}
              title={penaltyText(named.penalty, t)}
              onclick={() => give(named.penalty, named.name)}
            >
              {named.name}
            </button>
          {/each}
        </div>
      {/if}
      <form class="free" onsubmit={giveFree}>
        <select bind:value={kind} aria-label={t('penalties.kind')}>
          {#each kinds as k (k)}
            <option value={k}>{t(`penalties.kind.${k}`)}</option>
          {/each}
        </select>
        {#if kind === 'time' || kind === 'laps'}
          <label class="amount">
            <input
              type="number"
              min={kind === 'time' ? 0.1 : 1}
              step={kind === 'time' ? 0.1 : 1}
              bind:value
            />
            <span>{kind === 'time' ? t('penalties.unit_seconds') : t('penalties.unit_laps')}</span>
          </label>
        {/if}
        <input
          class="reason"
          type="text"
          maxlength="60"
          placeholder={t('penalties.reason')}
          bind:value={label}
        />
        <button class="primary" disabled={row === null || free === null}>
          <Gavel />{t('penalties.give')}
        </button>
      </form>
      {#if kind === 'stop_and_go'}
        <p class="hint">
          {t('penalties.stop_and_go_rules', {
            stand: snapshot.penalty_rules.stop_and_go.stand_ms / 1000,
            laps: snapshot.penalty_rules.stop_and_go.within_laps,
            replacement: snapshot.penalty_rules.stop_and_go.replacement_ms / 1000,
          })}
        </p>
      {/if}
    </div>

    {#if given.length > 0}
      <ul class="given">
        {#each given as penalty (penalty.id)}
          <li class:revoked={penalty.status === 'revoked'}>
            <span class="who">{name(penalty.lane)}</span>
            <span class="what">
              {penaltyText(penalty.penalty, t)}
              {#if penalty.name}· {penalty.name}{/if}
            </span>
            <span class="meta">
              {t('penalties.lap', { lap: penalty.lap })}
              {#if penalty.source !== 'race_control'}· {t(
                  `penalties.source.${penalty.source}`,
                )}{/if}
              {#if penalty.status !== 'active'}· {t(`penalties.status.${penalty.status}`)}{/if}
            </span>
            {#if penalty.status !== 'revoked'}
              <button type="button" onclick={() => revoke(penalty.id, penalty.heat)}>
                <Undo2 />{t('penalties.revoke')}
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </section>
{/if}

<style>
  .penalties {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  h2 {
    margin: 8px 0 0;
    font-size: 15px;
    color: var(--muted);
  }

  .give {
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

  .catalog,
  .free {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .amount {
    flex-direction: row;
    align-items: center;
  }

  .amount input {
    width: 5em;
  }

  .reason {
    width: 12em;
  }

  .hint {
    flex-basis: 100%;
  }

  .given {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .given li {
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

  .given li button {
    margin-left: auto;
  }

  .revoked .what {
    text-decoration: line-through;
    color: var(--muted);
  }
</style>
