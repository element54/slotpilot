<script lang="ts">
  // The fields for where the cars stand between the heats, as the race
  // page's panel (PositionsPanel.svelte) and the race views' dialog
  // (views/PositionsDialog.svelte) show them.
  import MarksForm from './MarksForm.svelte';
  import type { Translate } from './lib/i18n';
  import { positionMessages, type PositionField } from './lib/markEntry';
  import type { ClientMessage, Meeting } from './lib/protocol';

  let {
    meeting,
    fields,
    perLap,
    send,
    oncancel,
    t,
  }: {
    meeting: Meeting;
    /** The cars (`positionFields`). */
    fields: readonly PositionField[];
    /** The track's marks per lap; `null`: not known. */
    perLap: number | null;
    send: (message: ClientMessage) => void;
    /** With it, the form has a button to cancel. */
    oncancel?: () => void;
    t: Translate;
  } = $props();
</script>

<MarksForm
  fields={[]}
  optional={fields}
  {perLap}
  confirmLabel={t('positions.save')}
  onlyChanges
  onconfirm={(marks) => positionMessages(meeting, fields, marks).forEach(send)}
  {oncancel}
  {t}
/>
