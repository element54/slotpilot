<script lang="ts">
  // Ending a race in heats early that ends with the metre lap: it takes the
  // metre lap of every driver who has none yet, so that all are ranked
  // alike, with the position noted last filled in. In place of the plain
  // question before the end, on the race page and over the race views.
  // Opened by `askMetreLaps` in lib/confirm.ts.
  import MarksForm from './MarksForm.svelte';
  import Modal from './Modal.svelte';
  import type { DriverMetreLap, Snapshot } from './lib/protocol';
  import type { Translate } from './lib/i18n';
  import { openMetreLapFields } from './lib/markEntry';

  let {
    snapshot,
    onanswer,
    t,
  }: {
    /** The run as race control asked to end it. */
    snapshot: Pick<Snapshot, 'meeting' | 'state' | 'track'>;
    /** The metre laps to end it with; `null`: it goes on. */
    onanswer: (metreLaps: DriverMetreLap[] | null) => void;
    t: Translate;
  } = $props();

  const id = $props.id();
  const fields = $derived(openMetreLapFields(snapshot, t));
  let content = $state<HTMLElement | null>(null);
</script>

<Modal
  title={t('end_metre_laps.title')}
  describedby="{id}-text"
  onclose={() => onanswer(null)}
  initialFocus={() => content?.querySelector('input')}
>
  <div bind:this={content}>
    <div id="{id}-text">
      <p>{t('end_metre_laps.text')}</p>
      {#if snapshot.state === 'running'}
        <p class="running">{t('end_metre_laps.running')}</p>
      {/if}
    </div>
    <MarksForm
      {fields}
      perLap={snapshot.track.marks_per_lap ?? null}
      confirmLabel={t('action.end')}
      danger
      oncancel={() => onanswer(null)}
      onconfirm={(marks) =>
        onanswer(fields.map(({ driver }, index) => ({ driver, marks: marks[index] ?? 0 })))}
      {t}
    />
  </div>
</Modal>

<style>
  .running {
    font-weight: 700;
  }
</style>
