<script lang="ts">
  // Whether a lane is ready for the next start (the track's ready buttons),
  // in setup's row of the lane or the heat plan: the state as a badge, for
  // race control a button that turns it over (`set_ready`). Its text gives
  // way to the icon where there is little room (`.compact-text` in app.css,
  // or always, `compact`) and stays for screen readers.
  import Check from '@lucide/svelte/icons/check';
  import Hourglass from '@lucide/svelte/icons/hourglass';
  import type { MessageKey, Params } from './lib/i18n';
  import type { ClientMessage } from './lib/protocol';

  let {
    lane,
    name,
    ready,
    canMark,
    compact = false,
    send,
    t,
  }: {
    /** The track lane, counting from 0, and its name. */
    lane: number;
    name: string;
    ready: boolean;
    /** Race control may mark lanes ready or not ready. */
    canMark: boolean;
    /** Always only the icon, e.g. in the heat plan. */
    compact?: boolean;
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const text = $derived(t(ready ? 'ready.ready' : 'ready.waiting'));
  const action = $derived(t(ready ? 'ready.mark_waiting' : 'ready.mark_ready'));
</script>

{#snippet state()}
  {#if ready}<Check aria-hidden="true" />{:else}<Hourglass aria-hidden="true" />{/if}
  <span class={compact ? 'visually-hidden' : 'compact-text'}>{text}</span>
{/snippet}

{#if canMark}
  <button
    type="button"
    class="state-badge"
    class:running={ready}
    class:paused={!ready}
    title={action}
    aria-label={`${name}: ${text}. ${action}`}
    onclick={() => send({ type: 'set_ready', lane, ready: !ready })}
  >
    {@render state()}
  </button>
{:else}
  <span class="state-badge" class:running={ready} class:paused={!ready} title={text}>
    {@render state()}
  </span>
{/if}

<style>
  /* The badge's icon stands in its own gap, not a button's. */
  .state-badge > :global(svg) {
    margin: 0;
  }

  /* Without its text the badge still stands on the line of the row's text. */
  .state-badge::before {
    content: '\200b';
    align-self: baseline;
    margin-right: -0.55em;
  }

  button {
    border-color: currentColor;
  }
</style>
