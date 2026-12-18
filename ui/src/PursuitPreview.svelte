<script lang="ts">
  // Race control's start gaps before a pursuit race: each lane with its
  // driver, their best lap of the last qualifying and how long after the
  // first green they start, in the order they start (`pursuitPreview` in
  // lib/pursuit.ts, from the snapshot's `pursuit_preview`).
  import HelpTip from './HelpTip.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { laneName } from './lib/lanes';
  import type { Snapshot } from './lib/protocol';
  import { pursuitPreview, qualifyingBestText, startGapText } from './lib/pursuit';

  let {
    snapshot,
    t,
  }: {
    snapshot: Snapshot;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const gaps = $derived(pursuitPreview(snapshot));
</script>

{#if gaps.length > 0}
  <section class="pursuit-preview">
    <h2 class="section-head">
      {t('pursuit.preview')}<HelpTip
        {t}
        topic={t('pursuit.preview')}
        text={t('pursuit.preview_hint')}
      />
    </h2>
    <div class="table-frame">
      <table>
        <thead>
          <tr>
            <th>{t('column.lane')}</th>
            <th>{t('setup.driver')}</th>
            <th class="num">{t('pursuit.qualifying_best')}</th>
            <th class="num">{t('results.start_gap')}</th>
          </tr>
        </thead>
        <tbody>
          {#each gaps as gap (gap.lane)}
            {@const lane = snapshot.track.lanes[gap.lane]}
            <tr>
              <td>
                <span class="lane-dot" style:--lane-color={lane?.color} aria-hidden="true"></span>
                {laneName(snapshot.track.lanes, gap.lane, t)}
              </td>
              <td>
                {lane?.driver?.name ?? '–'}
                {#if lane?.team}<span class="cell-detail">{lane.team.name}</span>{/if}
              </td>
              <td class="num" class:muted={gap.best_ms === null}>
                {qualifyingBestText(gap.best_ms, t)}
              </td>
              <td class="num">{startGapText(gap.gap_ms, t)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </section>
{/if}

<style>
  .pursuit-preview {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  td.num {
    font-variant-numeric: tabular-nums;
  }
</style>
