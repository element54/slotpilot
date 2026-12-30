<script lang="ts">
  // The metre laps, entered over a race view: opens by itself on every
  // display of race control's once the time is up and somebody owes one
  // (`MetreLapPrompt`), and goes as soon as one of them has entered them.
  import MetreLapForm from '../MetreLapForm.svelte';
  import Modal from '../Modal.svelte';
  import type { Translate } from '../lib/i18n';
  import type { ClientMessage, Snapshot } from '../lib/protocol';

  let {
    snapshot,
    send,
    onlater,
    t,
  }: {
    snapshot: Snapshot;
    send: (message: ClientMessage) => void;
    onlater: () => void;
    t: Translate;
  } = $props();

  /** What was meant for the race as the dialog came (a tap or an Enter)
   * confirms nothing: the metre laps cannot be changed afterwards. */
  const SETTLE_MS = 700;
  const opened = performance.now();

  const id = $props.id();
  let content = $state<HTMLElement | null>(null);
</script>

<Modal
  title={t('metre_lap.title')}
  describedby="{id}-text"
  onclose={onlater}
  initialFocus={() => content?.querySelector('input')}
>
  <div bind:this={content}>
    <p id="{id}-text">{t('metre_lap.enter')}</p>
    <MetreLapForm
      {snapshot}
      send={(message) => {
        if (performance.now() - opened >= SETTLE_MS) send(message);
      }}
      {onlater}
      {t}
    />
  </div>
</Modal>
