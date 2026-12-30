<script lang="ts">
  // Where the cars stand between the heats, noted over a race view: race
  // control opens it by its button, and it goes once they are noted or the
  // next heat begins.
  import Modal from '../Modal.svelte';
  import PositionsForm from '../PositionsForm.svelte';
  import type { Translate } from '../lib/i18n';
  import { positionFields } from '../lib/markEntry';
  import type { ClientMessage, Meeting, Snapshot } from '../lib/protocol';

  let {
    snapshot,
    meeting,
    send,
    onclose,
    t,
  }: {
    snapshot: Snapshot;
    meeting: Meeting;
    send: (message: ClientMessage) => void;
    onclose: () => void;
    t: Translate;
  } = $props();

  const id = $props.id();
  let content = $state<HTMLElement | null>(null);
</script>

<Modal
  title={t('positions.title')}
  describedby="{id}-text"
  {onclose}
  initialFocus={() => content?.querySelector('input')}
>
  <div bind:this={content}>
    <p id="{id}-text">{t('metre_lap.positions')}</p>
    <PositionsForm
      {meeting}
      fields={positionFields(snapshot, t)}
      perLap={snapshot.track.marks_per_lap ?? null}
      {send}
      oncancel={onclose}
      {t}
    />
  </div>
</Modal>
