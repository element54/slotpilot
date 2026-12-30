<script lang="ts">
  // Ending a race early that ends with the metre lap: it takes every metre
  // lap still missing, so that all are ranked alike, in a race in heats with
  // the position noted last filled in. In place of the plain question before
  // the end, on the race page and over the race views.
  // Opened by `askMetreLaps` in lib/confirm.ts.
  import MarksForm from './MarksForm.svelte';
  import Modal from './Modal.svelte';
  import { commandText, wholeName } from './lib/commandText';
  import type { DriverMetreLap, Snapshot } from './lib/protocol';
  import type { Translate } from './lib/i18n';
  import { openMetreLapFields } from './lib/markEntry';
  import { openModals } from './lib/modals.svelte';

  let {
    snapshot,
    onanswer,
    t,
  }: {
    /** The run as race control asked to end it. */
    snapshot: Pick<
      Snapshot,
      'kind' | 'meeting' | 'open_metre_lap_lanes' | 'qualifying' | 'state' | 'track'
    >;
    /** The metre laps to end it with; `null`: it goes on. */
    onanswer: (metreLaps: DriverMetreLap[] | null) => void;
    t: Translate;
  } = $props();

  const id = $props.id();
  const fields = $derived(openMetreLapFields(snapshot, t));
  let content = $state<HTMLElement | null>(null);
</script>

<Modal
  title={t('end_metre_laps.title', { kind: wholeName(snapshot, t) })}
  describedby="{id}-text"
  onclose={() => onanswer(null)}
  initialFocus={() => content?.querySelector('input')}
>
  <div bind:this={content}>
    <div id="{id}-text">
      <p>{t(snapshot.meeting ? 'end_metre_laps.text' : 'end_metre_laps.text_race')}</p>
      {#if snapshot.state === 'running' && !openModals.stopped}
        <p class="running">
          {t(snapshot.meeting ? 'end_metre_laps.running' : 'end_metre_laps.running_race')}
        </p>
      {/if}
    </div>
    <MarksForm
      {fields}
      perLap={snapshot.track.marks_per_lap ?? null}
      confirmLabel={commandText('end', snapshot, t)}
      danger
      oncancel={() => onanswer(null)}
      onconfirm={(marks) =>
        onanswer(
          fields.map(({ driver, lane }, index) => ({ driver, lane, marks: marks[index] ?? 0 })),
        )}
      {t}
    />
  </div>
</Modal>

<style>
  .running {
    font-weight: 700;
  }
</style>
