<script lang="ts">
  // Race control enters the metre laps once the time of a race (or heat)
  // ending with them ran out: for each lane with a driver how far its car
  // got on the last lap, in marks. Only then is the race or heat over. In a
  // race in heats the metre lap counts after a driver's last heat; for the
  // others it may be noted where their cars go on from.
  import HelpTip from './HelpTip.svelte';
  import MetreLapForm from './MetreLapForm.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import type { ClientMessage, Snapshot } from './lib/protocol';

  let {
    snapshot,
    send,
    t,
  }: {
    snapshot: Snapshot;
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const id = $props.id();
</script>

<section class="panel wide marked metre-laps" aria-labelledby="{id}-title">
  <div class="with-help">
    <h2 id="{id}-title">{t('metre_lap.title')}</h2>
    <HelpTip {t} topic={t('metre_lap.title')} text={t('metre_lap.hint')} />
  </div>
  <p class="hint">{t('metre_lap.enter')}</p>
  <MetreLapForm {snapshot} {send} {t} />
</section>

<style>
  h2 {
    font-size: var(--text-xl);
  }
</style>
