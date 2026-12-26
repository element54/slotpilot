<script lang="ts">
  // The chaos button's first screen: one tap arms it. Browsers let a page
  // sound and vibrate only after a touch, and the chaos button must be able
  // to warn of a lost connection, so this tap only unlocks that, never
  // calls chaos; it is taken on `click`, the end of the touch, so nothing
  // below gets the rest of it. It covers race control's buttons too.
  import type { MessageKey, Params } from '../lib/i18n';

  let {
    t,
    onarm,
  }: {
    t: (key: MessageKey, params?: Params) => string;
    onarm: () => void;
  } = $props();
</script>

<div class="arm-screen">
  <button type="button" class="big" onclick={onarm}>
    <span class="label">{t('chaos_view.arm')}</span>
    <span class="note">{t('chaos_view.arm_hint')}</span>
  </button>
</div>

<style>
  /* As the chaos button itself, over everything, the menu too: in the
     page's colour, not --page-bg, which a background image makes
     transparent: what lies below must not show through. */
  .arm-screen {
    position: fixed;
    inset: 0;
    z-index: 16;
    box-sizing: border-box;
    padding: 12px;
    display: flex;
    background: var(--bg);
    font-family: var(--font-view);
    touch-action: manipulation;
    user-select: none;
    -webkit-user-select: none;
  }

  .big {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 24px;
    padding: 24px;
    border: 0;
    border-radius: 24px;
    background: var(--surface);
    color: var(--fg);
    -webkit-tap-highlight-color: transparent;
  }

  .label {
    /* On a narrow phone no wider than its longest word fits. */
    font-size: clamp(28px, min(11vw, (100vw - 72px) / 8), 96px);
    overflow-wrap: anywhere;
    font-weight: 900;
    text-align: center;
  }

  .note {
    max-width: 32em;
    font-size: 20px;
    font-weight: 600;
    color: var(--muted);
    text-align: center;
  }
</style>
