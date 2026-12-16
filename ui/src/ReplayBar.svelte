<script lang="ts">
  // The controls of a replay of a saved run: play and pause, where it
  // stands with a slider to jump anywhere, its speed (1×, 2×, 4×, 8×) and,
  // for the replay on every display, the button that ends it. The same bar
  // in race control, on the results page and over a race view.
  import Pause from '@lucide/svelte/icons/pause';
  import Play from '@lucide/svelte/icons/play';
  import Square from '@lucide/svelte/icons/square';
  import type { MessageKey, Params } from './lib/i18n';
  import type { ClientMessage, Replay } from './lib/protocol';
  import { REPLAY_SPEEDS, replayControl, replayTime, sliderRelease } from './lib/replay';

  let {
    replay,
    send,
    t,
    onstop = null,
  }: {
    replay: Replay;
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
    /** Ends the replay; `null`: it cannot be ended here (a display's own). */
    onstop?: (() => void) | null;
  } = $props();

  /** Where the slider is held while it is dragged; `null`: not dragged. */
  let held = $state<number | null>(null);
  const shown = $derived(held ?? replay.at_ms);

  /** Lets go of the slider: jumps to where it was held. Let go where the
   * drag began, it sends no `change`, so letting go of the pointer does it
   * too; whichever comes second finds nothing held. */
  function letGo() {
    const jump = sliderRelease(held, replay.length_ms);
    held = null;
    if (jump !== null) send(jump);
  }
</script>

<div class="replay-bar" role="group" aria-label={t('replay.controls')}>
  <span class="state-badge replay-badge">{t('replay.badge')}</span>
  <button
    type="button"
    class="icon-only"
    title={replay.paused ? t('replay.play') : t('replay.pause')}
    aria-label={replay.paused ? t('replay.play') : t('replay.pause')}
    onclick={() => send(replayControl({ paused: !replay.paused }))}
  >
    {#if replay.paused}<Play />{:else}<Pause />{/if}
  </button>
  <span class="time num">{replayTime(shown)}</span>
  <input
    type="range"
    min="0"
    max={replay.length_ms}
    step="100"
    value={shown}
    aria-label={t('replay.position')}
    oninput={(event) => (held = Number(event.currentTarget.value))}
    onchange={letGo}
    onpointerup={letGo}
    onpointercancel={() => (held = null)}
    onblur={() => (held = null)}
  />
  <span class="time num">{replayTime(replay.length_ms)}</span>
  <span class="speeds" role="group" aria-label={t('replay.speed')}>
    {#each REPLAY_SPEEDS as speed (speed)}
      <button
        type="button"
        class:primary={replay.speed === speed}
        aria-pressed={replay.speed === speed}
        onclick={() => send(replayControl({ speed }))}
      >
        {speed}×
      </button>
    {/each}
  </span>
  {#if onstop}
    <button type="button" onclick={onstop}><Square />{t('replay.stop')}</button>
  {/if}
</div>

<style>
  .replay-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  input[type='range'] {
    flex: 1 1 120px;
    min-width: 100px;
  }

  .time {
    min-width: 3.5em;
    text-align: center;
  }

  .speeds {
    display: inline-flex;
    gap: 4px;
  }

  .speeds button {
    min-width: 2.75em;
  }

  .replay-badge {
    background: var(--paused-bg);
    color: var(--paused-fg);
  }
</style>
