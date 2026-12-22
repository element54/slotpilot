<script lang="ts">
  // Race control's list of who is ready before a race starts and before
  // each heat of a race in heats (the track's ready buttons, the snapshot's
  // `ready`): each lane asked with its driver at the next start and whether
  // they are ready, which race control can set by hand.
  import HelpTip from './HelpTip.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import type { ClientMessage, Snapshot } from './lib/protocol';
  import { readyRows } from './lib/ready';

  let {
    snapshot,
    canMark,
    send,
    t,
  }: {
    snapshot: Snapshot;
    /** Race control may mark lanes ready or not ready. */
    canMark: boolean;
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const rows = $derived(readyRows(snapshot, t));
  const count = $derived(rows.filter((row) => row.ready).length);
</script>

{#if rows.length > 0}
  <section class="ready-panel">
    <h2 class="section-head">
      {t('ready.title', { ready: count, lanes: rows.length })}<HelpTip
        {t}
        topic={t('ready.title_plain')}
        text={t(snapshot.ready?.required ? 'ready.hint_required' : 'ready.hint')}
      />
    </h2>
    <div class="table-frame">
      <table>
        <thead>
          <tr>
            <th>{t('column.lane')}</th>
            <th>{t('setup.driver')}</th>
            <th>{t('ready.state')}</th>
            {#if canMark}<th><span class="visually-hidden">{t('ready.mark')}</span></th>{/if}
          </tr>
        </thead>
        <tbody>
          {#each rows as row (row.lane)}
            <tr>
              <td>
                <span
                  class="lane-dot"
                  style:--lane-color={snapshot.track.lanes[row.lane]?.color}
                  aria-hidden="true"
                ></span>
                {row.name}
              </td>
              <td class:muted={row.driver === null}>{row.driver ?? '–'}</td>
              <td>
                <span class="state-badge" class:running={row.ready} class:paused={!row.ready}>
                  {t(row.ready ? 'ready.ready' : 'ready.waiting')}
                </span>
              </td>
              {#if canMark}
                <td>
                  <button
                    class="small"
                    onclick={() => send({ type: 'set_ready', lane: row.lane, ready: !row.ready })}
                  >
                    {t(row.ready ? 'ready.mark_waiting' : 'ready.mark_ready')}
                  </button>
                </td>
              {/if}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </section>
{/if}

<style>
  .ready-panel {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
</style>
