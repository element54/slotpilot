<script lang="ts">
  // Race control's form for a penalty or a correction of one driver, opened
  // from their row of the standings (lib/raceForm.ts) and named by them. It
  // gets the focus as it opens; Escape in it closes it and is not also the
  // shortcut that pauses the race.
  import X from '@lucide/svelte/icons/x';
  import { untrack } from 'svelte';
  import CorrectionForm from './CorrectionForm.svelte';
  import HelpTip from './HelpTip.svelte';
  import IconButton from './IconButton.svelte';
  import PenaltyForm from './PenaltyForm.svelte';
  import { formatLapTime } from './lib/format';
  import type { MessageKey, Params } from './lib/i18n';
  import { heatsOf, heatTitle } from './lib/meeting';
  import { penaltyKindsFor } from './lib/penalties';
  import type { ClientMessage, PenaltyRules, Snapshot } from './lib/protocol';
  import type { RaceForm } from './lib/raceForm';
  import { recentLaps } from './lib/views/cockpit';

  let {
    form,
    snapshot,
    rules,
    name,
    send,
    onclose,
    t,
  }: {
    form: RaceForm;
    snapshot: Snapshot;
    /** The race profile's penalty catalog and stop-and-go rules; `null`
     * until they are known. */
    rules: PenaltyRules | null;
    /** Whom the form is for, as the standings call them. */
    name: string;
    send: (message: ClientMessage) => void;
    /** Sent, cancelled or closed. */
    onclose: () => void;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const id = $props.id();
  let section: HTMLElement;

  const targets = $derived([{ id: form.lane, label: name }]);
  const heat = $derived(form.heat === null ? {} : { heat: form.heat });
  const title = $derived.by(() => {
    const plan = heatsOf(snapshot);
    // One driver alone is named above.
    if (form.heat === null || !plan || plan.heats[form.heat]?.round === 'driver') return null;
    const { key, params } = heatTitle(plan.heats, form.heat);
    return t(key, params);
  });
  /** The driver's last laps, to find the one to correct. */
  const recent = $derived.by(() => {
    const standing = snapshot.standings.find((standing) => standing.lane === form.lane);
    if (!standing || standing.recent_laps_ms.length === 0) return null;
    const laps = recentLaps(standing, null);
    const text = laps
      .map((lap) => formatLapTime(lap.ms) + (lap.mark === 'off-pace' ? '*' : ''))
      .join(' · ');
    return laps.some((lap) => lap.mark === 'off-pace')
      ? `${text}. ${t('laps.off_pace_note')}`
      : text;
  });

  // The kind, not a button of the catalog: that would give a penalty to
  // whoever holds Enter a moment too long on the row's button.
  $effect(() =>
    untrack(() => {
      section.querySelector('select')?.focus({ preventScroll: true });
      section.scrollIntoView({ block: 'nearest' });
    }),
  );

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    // An open help closes first; it keeps the key to itself.
    if (section.querySelector('.help-tip-box.open')) return;
    event.preventDefault();
    event.stopPropagation();
    onclose();
  }
</script>

<!-- Focusable, so that a click beside its fields keeps the focus, and with
     it Escape, in the form. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
  bind:this={section}
  class="panel wide marked race-form"
  style:--lane-color={snapshot.track.lanes[form.lane]?.color}
  aria-labelledby="{id}-title"
  tabindex="-1"
  {onkeydown}
>
  <div class="head">
    <div>
      <div class="title">
        <h2 id="{id}-title">
          {t(form.kind === 'penalty' ? 'race.penalty_for' : 'race.correction_for', { name })}
        </h2>
        {#if form.kind === 'correction'}
          <HelpTip {t} topic={t('corrections.title')} text={t('corrections.hint')} />
        {/if}
      </div>
      {#if title}<span class="muted">{title}</span>{/if}
    </div>
    <IconButton icon={X} label={t('action.close')} onclick={onclose} />
  </div>
  {#if form.kind === 'correction'}
    <CorrectionForm
      single
      {targets}
      recent={() => recent}
      {t}
      oncancel={onclose}
      oncorrect={(lane, correction) => {
        send({ type: 'correct', lane, ...heat, correction });
        onclose();
      }}
    />
  {:else if rules}
    <PenaltyForm
      single
      {targets}
      kinds={penaltyKindsFor(snapshot.kind)}
      catalog={rules.catalog}
      stopAndGoHint={t('penalties.stop_and_go_rules', {
        stand: rules.stop_and_go.stand_ms / 1000,
        laps: rules.stop_and_go.within_laps,
        replacement: rules.stop_and_go.replacement_ms / 1000,
      })}
      {t}
      oncancel={onclose}
      ongive={(lane, penalty, named) => {
        send({
          type: 'give_penalty',
          lane,
          ...heat,
          penalty,
          ...(named === null ? {} : { name: named }),
        });
        onclose();
      }}
    />
  {/if}
</section>

<style>
  .race-form {
    /* Clear of the sticky command bar when scrolled to. */
    scroll-margin-block: var(--below-controls, 190px) 12px;
  }

  .race-form:focus {
    outline: none;
  }

  .head {
    display: flex;
    align-items: start;
    justify-content: space-between;
    gap: 12px;
  }

  .head > div {
    min-width: 0;
  }

  .title {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  h2 {
    min-width: 0;
    font-size: var(--text-xl);
    overflow-wrap: anywhere;
  }
</style>
