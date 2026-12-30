<script lang="ts">
  // Race control's command buttons in place of the chaos button, one below
  // the other and big enough for a thumb. They are locked at first: whoever
  // still taps on chaos must not hit one. Made anew each time they appear,
  // so the lock begins with them and no snapshot begins it again.
  import type { Snippet } from 'svelte';
  import { lockCommands } from '../lib/views/chaos';

  let { commands }: { commands: Snippet<[locked: boolean]> } = $props();

  let locked = $state(true);
  $effect(() => lockCommands(() => (locked = false)));
</script>

<div class="chaos-commands" class:locked>{@render commands(locked)}</div>

<style>
  .chaos-commands {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
  }

  .chaos-commands :global(.view-commands) {
    flex: 1;
    min-height: 0;
    align-items: stretch;
    gap: 12px;
  }

  .chaos-commands :global(.view-commands .commands) {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-auto-rows: minmax(44px, 140px);
    align-content: center;
    justify-content: stretch;
    gap: 12px;
  }

  .chaos-commands :global(.view-commands .command) {
    min-height: 0;
    padding: 4px 12px;
    font-size: 24px;
  }

  .chaos-commands :global(.view-commands .command-label > svg) {
    display: block;
  }

  /* Each has a row of its own. */
  .chaos-commands :global(.view-commands .apart) {
    display: none;
  }

  .chaos-commands.locked :global(.command) {
    filter: grayscale(1);
    opacity: 0.4;
  }

  /* This view has no shortcuts. */
  .chaos-commands :global(.view-commands .keys) {
    display: none;
  }

  /* A phone on its side: too low for all of them in one column. */
  @media (max-height: 500px) {
    .chaos-commands :global(.view-commands .commands:has(.command:nth-child(4))) {
      grid-template-columns: 1fr 1fr;
    }
  }
</style>
