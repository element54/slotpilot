<script lang="ts">
  // Race control's lap corrections for the run under way or just over:
  // split a lap the sensor missed a pass in, strike one, change a lap time
  // or add and take off laps; take the latest of a driver back. In a race
  // in heats, a correction goes to the heat on show.
  import CorrectionForm from './CorrectionForm.svelte';
  import RevocableList from './RevocableList.svelte';
  import { confirmDialog } from './lib/confirm';
  import { correctionsOfHeat, correctionText, revocableCorrections } from './lib/corrections';
  import { formatLapTime } from './lib/format';
  import type { MessageKey, Params } from './lib/i18n';
  import type { ClientMessage, Correction, Snapshot } from './lib/protocol';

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
  const targets = $derived(
    snapshot.standings.map((standing) => ({ id: standing.lane, label: name(standing.lane) })),
  );
  /** The heat corrections go to: the one on show. */
  const heat = $derived(
    snapshot.meeting === null ? null : (snapshot.meeting.current_heat ?? lastDrivenHeat()),
  );

  function lastDrivenHeat(): number | null {
    const heats = snapshot.meeting?.heats ?? [];
    for (let index = heats.length - 1; index >= 0; index--) if (heats[index].driven) return index;
    return null;
  }

  /** The last laps of standings row `row`, to find the lap to correct. */
  function recent(row: number): string | null {
    const laps = snapshot.standings.find((standing) => standing.lane === row)?.recent_laps_ms ?? [];
    return laps.length === 0 ? null : laps.map((ms) => formatLapTime(ms)).join(' · ');
  }

  function correct(row: number, correction: Correction) {
    send({ type: 'correct', lane: row, ...(heat === null ? {} : { heat }), correction });
  }

  const made = $derived(correctionsOfHeat(snapshot.corrections, heat));
  const revocable = $derived(revocableCorrections(made));
  const items = $derived(
    made.map((entry) => ({
      id: entry.id,
      who: name(entry.lane),
      what: correctionText(entry.correction, t),
      meta: entry.revoked ? t('corrections.revoked') : '',
      struck: entry.revoked,
      revocable: !entry.revoked && revocable.has(entry.id),
    })),
  );

  async function revoke(id: number) {
    const of = made.find((entry) => entry.id === id)?.heat ?? null;
    if (!(await confirmDialog(t, t('corrections.confirm_revoke')))) return;
    send({ type: 'revoke_correction', id, ...(of === null ? {} : { heat: of }) });
  }
</script>

<section class="corrections" aria-labelledby="corrections-title">
  <h2 id="corrections-title">
    {heat === null ? t('corrections.title') : t('corrections.title_heat', { heat: heat + 1 })}
  </h2>
  <CorrectionForm {targets} {recent} {t} oncorrect={correct} />
  <p class="hint">{t('corrections.hint')}</p>
  <RevocableList {items} revokeLabel={t('corrections.revoke')} onrevoke={revoke} />
</section>

<style>
  .corrections {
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
