<script lang="ts">
  // Race control's command buttons: those the state of the run allows, each
  // with its keys. Used on the race page and over the race views, which
  // place them; what a page adds comes beside the first of them, which is
  // the start wherever there is one, or as children after the buttons.
  import type { Snippet } from 'svelte';
  import { commandLabel } from './lib/commands';
  import type { MessageKey, Translate } from './lib/i18n';
  import { commandIcon } from './lib/icons';
  import type { ClientMessage, DeviceStatus, RaceCommand, Snapshot } from './lib/protocol';
  import CloudRain from '@lucide/svelte/icons/cloud-rain';
  import Sun from '@lucide/svelte/icons/sun';
  import { blockedBy, giveCommand, inHeats, offeredCommands, weatherCall } from './lib/raceControl';
  import { keysOf, type ShortcutKey } from './lib/shortcuts';
  import { isCountingDown } from './lib/startLights';

  let {
    snapshot,
    devices,
    send,
    locked = false,
    besideFirst,
    children,
    t,
  }: {
    snapshot: Snapshot;
    devices: readonly DeviceStatus[];
    send: (message: ClientMessage) => void;
    /** None can be pressed for now. */
    locked?: boolean;
    /** Stays mounted while the buttons change. */
    besideFirst?: Snippet;
    children?: Snippet;
    t: Translate;
  } = $props();

  const commands = $derived(offeredCommands(snapshot));
  const heats = $derived(inHeats(snapshot));
  const countingDown = $derived(isCountingDown(snapshot.start_lights ?? null));
  const weather = $derived(weatherCall(snapshot));

  const keyNames: Record<ShortcutKey, MessageKey> = {
    enter: 'key.enter',
    escape: 'key.escape',
    space: 'key.space',
  };
</script>

{#snippet button(command: RaceCommand)}
  {@const Icon = commandIcon(command, snapshot.state, countingDown)}
  {@const reason = blockedBy(command, snapshot, devices, t)}
  <button
    class="command command-{command}"
    disabled={locked || reason !== null}
    title={reason ?? undefined}
    onclick={() => void giveCommand(command, snapshot, send, t)}
  >
    <span class="command-label">
      <Icon />{t(commandLabel(command, snapshot.state, heats, countingDown))}
    </span>
    {#if keysOf(command).length > 0}
      <span class="keys" aria-hidden="true">
        {#each keysOf(command) as key (key)}<kbd>{t(keyNames[key])}</kbd>{/each}
      </span>
    {/if}
  </button>
{/snippet}

<div class="commands">
  {#each commands.slice(0, 1) as command (command)}{@render button(command)}{/each}
  {@render besideFirst?.()}
  {#each commands.slice(1) as command (command)}{@render button(command)}{/each}
  {#if weather}
    {@const rain = weather.rain}
    <button
      class="command command-weather"
      disabled={locked}
      title={t(rain ? 'action.rain_on_hint' : 'action.rain_off_hint')}
      onclick={() => send({ type: 'weather', rain })}
    >
      <span class="command-label">
        {#if rain}<CloudRain />{:else}<Sun />{/if}{t(rain ? 'action.rain_on' : 'action.rain_off')}
      </span>
    </button>
  {/if}
  {@render children?.()}
</div>

<style>
  .commands {
    display: flex;
    gap: 12px;
    flex-wrap: wrap;
    align-items: stretch;
  }

  /* Big enough to hit on a tablet or from a step away. */
  .command {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-height: 64px;
    min-width: 120px;
    font-size: var(--text-2xl);
    font-weight: 700;
    padding: 12px 20px;
    border-radius: 14px;
  }

  .command-label {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .keys {
    display: flex;
    gap: 4px;
    font-size: var(--text-sm);
    font-weight: 500;
  }

  .command-start,
  .command-resume {
    background: var(--accent);
    color: var(--accent-fg);
    border-color: var(--accent);
  }

  /* On a phone smaller, upright two beside each other, so they leave room for the rest;
     there are no keys to press. */
  @media (max-width: 640px), (max-height: 500px) {
    .commands {
      gap: 8px;
    }

    .command {
      flex: 1 1 auto;
      min-height: 48px;
      min-width: 0;
      padding: 8px 10px;
      font-size: var(--text-lg);
    }

    .keys {
      display: none;
    }
  }
</style>
