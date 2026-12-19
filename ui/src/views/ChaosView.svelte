<script lang="ts">
  // A phone as a chaos button: the race's state in a bar at the top, the
  // rest of the screen one button that calls chaos at the first touch, as
  // a chaos button without a lane does, while something runs or the start
  // lights count down. It flashes and, where the phone can, vibrates at
  // once; the bar shows the pause once the service has it. For race control
  // its command buttons take the button's place while nothing runs. The
  // screen stays on while the view shows. While the page warns of a lost
  // connection (`lost`, ViewPage) the button calls nothing. As the block
  // `chaos-button` (`block`) it fills its field instead of the screen.
  import type { Snippet } from 'svelte';
  import type { MessageKey, Params } from '../lib/i18n';
  import { browserAwakeEnv, keepAwake } from '../lib/keepAwake';
  import type { Snapshot } from '../lib/protocol';
  import { isCountingDown } from '../lib/startLights';
  import { chaosButton } from '../lib/views/chaos';
  import ChaosCommands from './ChaosCommands.svelte';

  interface Props {
    snapshot: Snapshot;
    t: (key: MessageKey, params?: Params) => string;
    /** Calls chaos. */
    onchaos: () => void;
    /** Race control's buttons, in place of the chaos button while given;
     * `locked`: none can be pressed. */
    commands?: Snippet<[locked: boolean]>;
    /** A run broken off waits to be recovered: the buttons are a link. */
    recovery: boolean;
    /** What shows is a replay: the button calls nothing. */
    replay?: boolean;
    /** The page warns that the connection is lost: the button calls
     * nothing. */
    lost?: boolean;
    /** Shown as a block of a layout: it fills its field, not the screen. */
    block?: boolean;
  }

  let {
    snapshot,
    t,
    onchaos,
    commands,
    recovery,
    replay = false,
    lost = false,
    block = false,
  }: Props = $props();

  /** How long the button flashes after a touch. */
  const FLASH_MS = 400;
  /** How long the phone vibrates after a touch. */
  const VIBRATE_MS = 120;

  const button = $derived(
    chaosButton(
      snapshot.state,
      isCountingDown(snapshot.start_lights),
      snapshot.chaos_switches,
      replay,
      lost,
    ),
  );

  let flashing = $state(false);
  let flashTimer: ReturnType<typeof setTimeout> | undefined;
  /** Shown from a touch until the state changes. */
  let called = $state(false);

  $effect(() => keepAwake(browserAwakeEnv()));

  // A new state (a pause, a countdown called off): the touch is answered.
  $effect(() => {
    void button.status;
    called = false;
  });

  function call() {
    if (!button.active) return;
    onchaos();
    called = true;
    flashing = true;
    clearTimeout(flashTimer);
    flashTimer = setTimeout(() => (flashing = false), FLASH_MS);
    navigator.vibrate?.(VIBRATE_MS);
  }
</script>

<div class="chaos-view" class:as-block={block}>
  <div
    class="status"
    class:running={snapshot.state === 'running'}
    class:paused={snapshot.state === 'paused'}
    role="status"
  >
    {t(button.status)}
  </div>
  {#if commands}
    <!-- What appears anew is locked anew. -->
    {#key recovery}
      <ChaosCommands {commands} />
    {/key}
  {:else}
    <button
      type="button"
      class="big"
      class:active={button.active}
      class:flashing
      aria-disabled={!button.active}
      onpointerdown={(event) => {
        if (event.button === 0) call();
      }}
      onclick={(event) => {
        // Keys press it too; a touch called it already on pointerdown.
        if (event.detail === 0) call();
      }}
    >
      <span class="label">{t('chaos_view.button')}</span>
      {#if called}
        <span class="note">{t('chaos_view.called')}</span>
      {:else if replay}
        <span class="note">{t('chaos_view.replay')}</span>
      {:else if !button.active}
        <span class="note">{t('chaos_view.inactive')}</span>
      {/if}
    </button>
  {/if}
</div>

<style>
  .chaos-view {
    box-sizing: border-box;
    height: 100dvh;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    font-family: var(--font-view);
    background: var(--page-bg);
    touch-action: manipulation;
    user-select: none;
    -webkit-user-select: none;
  }

  /* As a block: its field, on the layout's background, the label as large
     as the field's width and height allow. */
  .chaos-view.as-block {
    flex: 1;
    height: auto;
    min-height: 0;
    padding: 0;
    background: none;
    container-type: size;
  }

  .as-block .label {
    font-size: clamp(16px, min(18cqw, 30cqh), 140px);
  }

  .status {
    padding: 14px 16px;
    border-radius: 14px;
    background: var(--surface);
    color: var(--fg);
    font-size: 24px;
    font-weight: 700;
    text-align: center;
  }

  .status.running {
    background: var(--running-bg);
    color: var(--running-fg);
  }

  .status.paused {
    background: var(--paused-bg);
    color: var(--paused-fg);
  }

  .big {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 16px;
    border: 0;
    border-radius: 24px;
    background: var(--surface);
    color: var(--faint);
    -webkit-tap-highlight-color: transparent;
    transition: background-color 0.3s;
  }

  .big.active {
    background: var(--button-danger);
    color: var(--button-danger-fg);
  }

  .big.flashing {
    background: var(--button-warning);
    color: var(--button-warning-fg);
    transition: none;
  }

  .label {
    font-size: clamp(48px, 18vw, 140px);
    font-weight: 900;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .note {
    font-size: 20px;
    font-weight: 600;
  }
</style>
