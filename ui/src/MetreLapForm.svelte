<script lang="ts">
  // The fields for the metre laps of a race or heat whose time ran out, as
  // the race page's panel and the race views' dialog show them: those owed,
  // and below them, optional, where the cars of the others stand.
  import MarksForm from './MarksForm.svelte';
  import type { Translate } from './lib/i18n';
  import { marksByLane, metreLapFields } from './lib/markEntry';
  import type { ClientMessage, Snapshot } from './lib/protocol';

  let {
    snapshot,
    send,
    onlater,
    t,
  }: {
    snapshot: Snapshot;
    send: (message: ClientMessage) => void;
    /** With it, the form has a button "Later". */
    onlater?: () => void;
    t: Translate;
  } = $props();

  const { owed, positions } = $derived(metreLapFields(snapshot, t));
</script>

<MarksForm
  fields={owed}
  optional={positions}
  optionalTitle={t('metre_lap.positions')}
  perLap={snapshot.track.marks_per_lap ?? null}
  confirmLabel={t('metre_lap.confirm')}
  onconfirm={(marks) =>
    send({
      type: 'enter_metre_laps',
      marks: marksByLane([...owed, ...positions], marks, snapshot.track.lanes.length),
    })}
  oncancel={onlater}
  cancelLabel={t('metre_lap.later')}
  {t}
/>
