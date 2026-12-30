<script lang="ts">
  // Race control's command buttons: those the state of the run allows, each
  // with its keys. Used on the race page and over the race views, which
  // place them; what a page adds comes beside the first of them, which is
  // the start wherever there is one, or as children after the buttons. Over
  // a race view they fold during a run (`fold`): only the pause and a button
  // that brings out the others stay, and with `drivers` the button that opens
  // the list of drivers and says who waits for a lane.
  import type { Snippet } from 'svelte';
  import { commandLines, verbLine } from './lib/commandText';
  import { dayStep, stepText } from './lib/evening';
  import type { MessageKey, Translate } from './lib/i18n';
  import { commandIcon } from './lib/icons';
  import type { ClientMessage, DeviceStatus, RaceCommand, Snapshot } from './lib/protocol';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import ChevronUp from '@lucide/svelte/icons/chevron-up';
  import ChevronsRight from '@lucide/svelte/icons/chevrons-right';
  import CloudRain from '@lucide/svelte/icons/cloud-rain';
  import Flag from '@lucide/svelte/icons/flag';
  import MapPin from '@lucide/svelte/icons/map-pin';
  import Repeat from '@lucide/svelte/icons/repeat';
  import Ruler from '@lucide/svelte/icons/ruler';
  import Shuffle from '@lucide/svelte/icons/shuffle';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import Sun from '@lucide/svelte/icons/sun';
  import Users from '@lucide/svelte/icons/users';
  import { partsOf } from './lib/meeting';
  import { blockedBy, giveCommand, offeredCommands, weatherCall } from './lib/raceControl';
  import { keysOf, releaseFocus, type ShortcutKey } from './lib/shortcuts';
  import { isCountingDown } from './lib/startLights';

  let {
    snapshot,
    devices,
    send,
    locked = false,
    fold = null,
    onmetrelaps,
    onpositions,
    ondraw,
    drivers = null,
    driverChange = null,
    onleave,
    besideFirst,
    children,
    t,
  }: {
    snapshot: Snapshot;
    devices: readonly DeviceStatus[];
    send: (message: ClientMessage) => void;
    /** None can be pressed for now. */
    locked?: boolean;
    /** Whether they fold, whether they are out now, and what the page gives
     * by buttons of its own (`elsewhere`); `null`: all show. */
    fold?: { open: boolean; elsewhere: readonly RaceCommand[]; ontoggle: () => void } | null;
    /** With it, a button for the metre laps comes first. */
    onmetrelaps?: () => void;
    /** With it, a button after the commands for where the cars stand. */
    onpositions?: () => void;
    /** With it, one to draw again who drives when. */
    ondraw?: () => void;
    /** With it, a button opens the list of drivers; `waiting`: who waits for
     * a lane. */
    drivers?: { waiting: readonly string[]; onopen: () => void } | null;
    /** With it, a button beside the first hands team cars to other drivers,
     * never folded; it stands out while a change is `due`. */
    driverChange?: { due: boolean; onopen: () => void } | null;
    /** A result is left. */
    onleave?: () => void;
    /** Stays mounted while the buttons change. */
    besideFirst?: Snippet;
    children?: Snippet;
    t: Translate;
  } = $props();

  const commands = $derived(
    offeredCommands(snapshot).filter((command) => !fold?.elsewhere.includes(command)),
  );
  const countingDown = $derived(isCountingDown(snapshot.start_lights ?? null));
  const weather = $derived(weatherCall(snapshot));
  /** Where leaving the result leads while a race day is open. */
  const step = $derived(dayStep(snapshot));

  async function give(command: RaceCommand) {
    if (command === 'back_to_setup') onleave?.();
    await giveCommand(command, snapshot, send, t);
  }
  /** The first command, which stays when the others fold only if it is the
   * pause. */
  const lead = $derived(
    commands.slice(0, 1).filter((command) => fold === null || command === 'pause'),
  );
  const rest = $derived<(RaceCommand | 'weather')[]>(
    fold && !fold.open
      ? []
      : [...commands.slice(lead.length), ...(weather ? (['weather'] as const) : [])],
  );

  /** The end of the whole race stands apart from the commands before it,
   * which act on the heat, group or driver under way or next. */
  const apart = $derived(partsOf(snapshot) !== null && rest.includes('end'));

  const keyNames: Record<ShortcutKey, MessageKey> = {
    enter: 'key.enter',
    escape: 'key.escape',
    space: 'key.space',
  };
</script>

{#snippet keys(command: RaceCommand)}
  {#if keysOf(command).length > 0}
    <span class="keys" aria-hidden="true">
      {#each keysOf(command) as key (key)}<kbd>{t(keyNames[key])}</kbd>{/each}
    </span>
  {/if}
{/snippet}

{#snippet button(command: RaceCommand)}
  {@const leads = command === 'back_to_setup' ? step : null}
  {@const Icon =
    leads === null
      ? commandIcon(command, snapshot.state, countingDown)
      : leads === 'close'
        ? Flag
        : ChevronsRight}
  {@const reason = blockedBy(command, snapshot, devices, t)}
  {@const lines = leads === null ? commandLines(command, snapshot, t) : [stepText(leads, t)]}
  <button
    class="command command-{command}"
    class:goes-on={leads !== null}
    disabled={locked || reason !== null}
    title={reason ?? undefined}
    onclick={() => void give(command)}
  >
    <span class="command-label" class:broken={lines.length > 1}>
      <Icon /><span class="lines">
        {#each lines as line, i (i)}
          <span>
            {line}
            {#if command === 'end' && i === verbLine(lines, snapshot, t)}
              <span class="note">{t('action.end_note')}</span>
            {/if}
            {#if i > 0 && i === lines.length - 1}{@render keys(command)}{/if}
          </span>
        {/each}
      </span>
    </span>
    {#if lines.length === 1}{@render keys(command)}{/if}
  </button>
{/snippet}

{#snippet either(command: RaceCommand | 'weather')}
  {#if apart && command === 'end'}<span class="apart"></span>{/if}
  {#if command !== 'weather'}
    {@render button(command)}
  {:else if weather}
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
{/snippet}

<!-- It only sees the clicks on its buttons pass. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="commands" class:folding={fold !== null} onclickcapture={releaseFocus}>
  {#if onmetrelaps}
    <button class="command command-metre-laps" disabled={locked} onclick={onmetrelaps}>
      <span class="command-label"><Ruler />{t('metre_lap.open')}</span>
    </button>
  {/if}
  {#each lead as command (command)}{@render button(command)}{/each}
  {@render besideFirst?.()}
  {#if drivers}
    {@const { waiting, onopen } = drivers}
    <button
      class="command command-drivers"
      disabled={locked}
      aria-haspopup="dialog"
      title={waiting.length > 0 ? `${t('field.waiting')}: ${waiting.join(', ')}` : undefined}
      onclick={onopen}
    >
      <span class="command-label">
        <Users /><span>
          {t('drivers.open')}{waiting.length > 0
            ? ` · ${t('drivers.waiting', { count: waiting.length })}`
            : ''}
        </span>
      </span>
      {#if waiting.length > 0}<span class="waiting">{waiting.join(', ')}</span>{/if}
    </button>
  {/if}
  {#if driverChange}
    {@const { due, onopen } = driverChange}
    <button
      class="command command-driver-change"
      class:due
      disabled={locked}
      aria-haspopup="dialog"
      onclick={onopen}
    >
      <span class="command-label">
        <Repeat />{t(due ? 'driver_change.due' : 'driver_change.open')}
      </span>
    </button>
  {/if}
  {#if fold}
    {@const { open, ontoggle } = fold}
    <button class="command command-more" aria-expanded={open} onclick={ontoggle}>
      <span class="command-label">
        <SlidersHorizontal />{t('action.controls')}
        {#if open}<ChevronDown />{:else}<ChevronUp />{/if}
      </span>
    </button>
  {/if}
  {#each children ? rest.slice(0, -1) : rest as command (command)}
    {@render either(command)}
  {/each}
  {#if onpositions}
    <button class="command command-positions" disabled={locked} onclick={onpositions}>
      <span class="command-label"><MapPin />{t('positions.open')}</span>
    </button>
  {/if}
  {#if ondraw}
    <button class="command command-draw" disabled={locked} onclick={ondraw}>
      <span class="command-label"><Shuffle />{t('meeting.draw_again')}</span>
    </button>
  {/if}
  {#if children}
    <!-- With the last button, so that what follows never wraps alone. -->
    <div class="last">
      {#each rest.slice(-1) as command (command)}{@render either(command)}{/each}
      {@render children()}
    </div>
  {/if}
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
    padding: 12px 16px;
    border-radius: 14px;
  }

  .command-label {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .keys {
    display: inline-flex;
    gap: 4px;
    font-size: var(--text-sm);
    font-weight: 500;
  }

  /* What it does and what to, one below the other. */
  .lines {
    display: grid;
    justify-items: start;
    text-align: start;
    line-height: 1.15;
  }

  .note {
    font-size: var(--text-sm);
    font-weight: 500;
  }

  /* A wider gap, which leaves no trace where the row ends. */
  .apart {
    width: 8px;
  }

  /* Who waits, as far as there is room. */
  .waiting {
    max-width: 18em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    font-weight: 500;
  }

  .last {
    display: flex;
    flex: 1 1 auto;
    gap: inherit;
    align-items: stretch;
  }

  .command-start,
  .goes-on,
  .command-metre-laps,
  .command-resume {
    background: var(--accent);
    color: var(--accent-fg);
    border-color: var(--accent);
  }

  .command-driver-change.due {
    background: var(--button-warning);
    color: var(--button-warning-fg);
    border-color: var(--button-warning);
  }

  /* Over a view that shows a race: no larger than a finger needs. */
  .folding {
    gap: 8px;
  }

  .folding .command {
    min-height: 48px;
    min-width: 0;
    padding: 8px 16px;
    font-size: var(--text-lg);
  }

  .folding .keys {
    display: none;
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

    .waiting {
      max-width: 10em;
    }
  }

  /* Upright those of the whole begin a row of their own after those of the
     part under way. The icons beside two lines and the note go for room; the
     question before the end says that it keeps the result, too. */
  @media (max-width: 640px) {
    .command + .apart:not(.command-start + .apart) {
      flex-basis: 100%;
    }

    .note,
    .broken > :global(svg) {
      display: none;
    }

    .command:has(> .broken) {
      padding-inline: 6px;
    }
  }
</style>
