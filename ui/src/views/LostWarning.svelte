<script lang="ts">
  // The warning of a lost connection on the chaos button and the phone
  // view: the whole screen red, over the view, so that its buttons cannot
  // be pressed (what they send would be dropped). The menu stays above it.
  // Tone and vibration come from `ConnectionAlarm` (lib/views/connectionAlarm.ts).
  import type { MessageKey, Params } from '../lib/i18n';

  let {
    t,
    lanes,
  }: {
    t: (key: MessageKey, params?: Params) => string;
    /** Whether it covers a view with lanes, whose times stand still (the
     * phone view), else one without (the chaos button). */
    lanes: boolean;
  } = $props();
</script>

<div class="lost-warning" role="alert">
  <p class="title">{t('connection_alarm.title')}</p>
  <p class="what">{t(lanes ? 'connection_alarm.phone' : 'connection_alarm.chaos')}</p>
  <p class="retrying">{t('connection_alarm.retrying')}</p>
</div>

<style>
  /* Over everything a view may cover itself with, and over the lost
     connection's notice, but below the menu. */
  .lost-warning {
    position: fixed;
    inset: 0;
    z-index: 13;
    box-sizing: border-box;
    padding: 24px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 20px;
    background: var(--button-danger);
    color: var(--button-danger-fg);
    font-family: var(--font-view);
    text-align: center;
    touch-action: manipulation;
    user-select: none;
    -webkit-user-select: none;
  }

  p {
    margin: 0;
  }

  .title {
    font-size: clamp(36px, 11vw, 96px);
    font-weight: 900;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }

  .what {
    font-size: clamp(22px, 6vw, 40px);
    font-weight: 700;
  }

  .retrying {
    font-size: 20px;
    font-weight: 600;
    opacity: 0.85;
  }
</style>
