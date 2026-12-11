<script lang="ts">
  // Race control's penalties for the run under way or just over: give one
  // to a driver from the race profile's catalog or entered freely, and take
  // one back. In a race in heats, a penalty goes to the heat on show.
  import PenaltyForm from './PenaltyForm.svelte';
  import RevocableList from './RevocableList.svelte';
  import { confirmDialog } from './lib/confirm';
  import type { MessageKey, Params } from './lib/i18n';
  import { penaltiesOfHeat, penaltyKindsFor, penaltyText } from './lib/penalties';
  import type { ClientMessage, Penalty, PenaltyRules, Snapshot } from './lib/protocol';

  let {
    snapshot,
    rules,
    name,
    send,
    t,
  }: {
    snapshot: Snapshot;
    /** The race profile's penalty catalog and stop-and-go rules. */
    rules: PenaltyRules;
    /** What the standings call row `row`: its driver, else the lane. */
    name: (row: number) => string;
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const kinds = $derived(penaltyKindsFor(snapshot.kind));
  /** The rows of the standings, in their order. */
  const targets = $derived(
    snapshot.standings.map((standing) => ({ id: standing.lane, label: name(standing.lane) })),
  );
  /** The heat penalties go to: the one on show. */
  const heat = $derived(
    snapshot.meeting === null ? null : (snapshot.meeting.current_heat ?? lastDrivenHeat()),
  );

  function lastDrivenHeat(): number | null {
    const heats = snapshot.meeting?.heats ?? [];
    for (let index = heats.length - 1; index >= 0; index--) if (heats[index].driven) return index;
    return null;
  }

  function give(row: number, penalty: Penalty, named: string | null) {
    send({
      type: 'give_penalty',
      lane: row,
      ...(heat === null ? {} : { heat }),
      penalty,
      ...(named === null ? {} : { name: named }),
    });
  }

  /** The penalties of the run, newest first: of the heat on show in a race
   * in heats. */
  const given = $derived(penaltiesOfHeat(snapshot.penalties, heat));
  const items = $derived(
    given.map((penalty) => ({
      id: penalty.id,
      who: name(penalty.lane),
      what: penaltyText(penalty.penalty, t) + (penalty.name ? ` · ${penalty.name}` : ''),
      meta: [
        t('penalties.lap', { lap: penalty.lap }),
        ...(penalty.source === 'race_control' ? [] : [t(`penalties.source.${penalty.source}`)]),
        ...(penalty.status === 'active' ? [] : [t(`penalties.status.${penalty.status}`)]),
      ].join(' · '),
      struck: penalty.status === 'revoked',
      revocable: penalty.status !== 'revoked',
    })),
  );

  async function revoke(id: number) {
    const of = given.find((penalty) => penalty.id === id)?.heat ?? null;
    if (!(await confirmDialog(t, t('penalties.confirm_revoke')))) return;
    send({ type: 'revoke_penalty', id, ...(of === null ? {} : { heat: of }) });
  }
</script>

{#if kinds.length > 0}
  <section class="penalties" aria-labelledby="penalties-title">
    <h2 id="penalties-title">
      {heat === null ? t('penalties.title') : t('penalties.title_heat', { heat: heat + 1 })}
    </h2>
    <PenaltyForm
      {targets}
      {kinds}
      catalog={rules.catalog}
      stopAndGoHint={t('penalties.stop_and_go_rules', {
        stand: rules.stop_and_go.stand_ms / 1000,
        laps: rules.stop_and_go.within_laps,
        replacement: rules.stop_and_go.replacement_ms / 1000,
      })}
      {t}
      ongive={give}
    />
    <RevocableList {items} revokeLabel={t('penalties.revoke')} onrevoke={revoke} />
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
    font-size: var(--text-base);
    color: var(--muted);
  }
</style>
