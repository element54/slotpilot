<script lang="ts">
  // Between the heats of a race in heats ending with the metre lap: where
  // the cars stand whose drivers go on from there in their next heat. Race
  // control may note and correct it; the heat plan shows it ("Starts at
  // 47"), and it counts for nothing.
  import HelpTip from './HelpTip.svelte';
  import MarksForm from './MarksForm.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { positionMessages, type PositionField } from './lib/markEntry';
  import type { ClientMessage, Meeting } from './lib/protocol';

  let {
    meeting,
    fields,
    perLap,
    send,
    t,
  }: {
    meeting: Meeting;
    /** The cars (`positionFields`). */
    fields: readonly PositionField[];
    /** The track's marks per lap; `null`: not known. */
    perLap: number | null;
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const id = $props.id();
</script>

<section class="panel wide positions" aria-labelledby="{id}-title">
  <div class="with-help">
    <h2 id="{id}-title">{t('positions.title')}</h2>
    <HelpTip {t} topic={t('positions.title')} text={t('positions.hint')} />
  </div>
  <p class="hint">{t('metre_lap.positions')}</p>
  <MarksForm
    fields={[]}
    optional={fields}
    {perLap}
    confirmLabel={t('positions.save')}
    onlyChanges
    onconfirm={(marks) => positionMessages(meeting, fields, marks).forEach(send)}
    {t}
  />
</section>

<style>
  h2 {
    font-size: var(--text-xl);
  }
</style>
