<script lang="ts">
  // Race control's buttons over a race view, at the bottom of its winner
  // screen or in place of the chaos button. During a run they fold (`folds`)
  // and those brought out go again once nobody has used them for a while
  // (FoldTimer). What the race page says in its notices stands here beside
  // them: why a start is held back, a command refused, a run to recover.
  import type { Translate } from '../lib/i18n';
  import { pageUrl } from '../lib/menu';
  import { openModals } from '../lib/modals.svelte';
  import type {
    ClientMessage,
    DeviceStatus,
    ErrorCode,
    RaceCommand,
    Snapshot,
  } from '../lib/protocol';
  import { leftOutNotice } from '../lib/field';
  import { blockedBy, offeredCommands } from '../lib/raceControl';
  import { FoldTimer } from '../lib/views/foldTimer';
  import RaceCommands from '../RaceCommands.svelte';

  let {
    snapshot,
    devices,
    recovery,
    error,
    send,
    locked = false,
    folds = null,
    busy = false,
    onmetrelaps,
    onpositions,
    ondraw,
    drivers = null,
    driverChange = null,
    onleave,
    t,
  }: {
    snapshot: Snapshot;
    devices: readonly DeviceStatus[];
    /** A run broken off waits to be continued or thrown away. */
    recovery: boolean;
    /** Why the last command was refused. */
    error: ErrorCode | null;
    send: (message: ClientMessage) => void;
    /** Nothing can be pressed for now. */
    locked?: boolean;
    /** Whether they fold now (`foldedCommands`); `null`: all show. */
    folds?: { elsewhere: readonly RaceCommand[] } | null;
    /** A menu is open: they do not fold meanwhile. */
    busy?: boolean;
    /** Opens the dialog for the metre laps, while they are asked for. */
    onmetrelaps?: () => void;
    /** Opens the dialog for where the cars stand, while it may be noted. */
    onpositions?: () => void;
    /** Draws again who drives when, while that may be. */
    ondraw?: () => void;
    /** Opens the list of drivers, while they can be changed, and who waits
     * for a lane. */
    drivers?: { waiting: readonly string[]; onopen: () => void } | null;
    /** Opens the dialog that hands team cars to other drivers, while that
     * may be, and whether a planned change is due. */
    driverChange?: { due: boolean; onopen: () => void } | null;
    /** A result is left. */
    onleave?: () => void;
    t: Translate;
  } = $props();

  const reason = $derived(
    offeredCommands(snapshot)
      .map((command) => blockedBy(command, snapshot, devices, t))
      .find((reason) => reason !== null) ?? null,
  );

  /** The start waits only for drivers to be taken off the list. */
  const tooMany = $derived(reason !== null && reason === leftOutNotice(snapshot, t));

  let bar: HTMLElement;
  /** Whether the folded buttons are out. */
  let open = $state(false);
  const timer = new FoldTimer(
    () => (open = false),
    () => busy || openModals.count > 0 || bar.querySelector(':focus-visible') !== null,
  );
  const folding = $derived(folds !== null);
  $effect(() => {
    if (!folding) open = false;
  });
  $effect(() => {
    if (open) timer.start();
    return () => timer.stop();
  });
</script>

<!-- Each use keeps the buttons out; it is no control itself. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="view-commands"
  role="group"
  aria-label={t('nav.section.race_control')}
  bind:this={bar}
  onpointerdown={() => timer.use()}
  onpointermove={() => timer.use()}
  onkeydown={() => timer.use()}
>
  {#if error}
    <p role="alert">{t(`error.${error}`)}</p>
  {/if}
  {#if recovery}
    <p role="status"><a href={locked ? undefined : pageUrl('race')}>{t('recovery.title')}</a></p>
  {:else}
    {#if reason}
      <p role="status">
        {reason}
        {#if tooMany && drivers}
          {@const { onopen } = drivers}
          <button
            class="change"
            disabled={locked}
            aria-haspopup="dialog"
            onclick={(event) => {
              if (event.detail > 0) event.currentTarget.blur();
              onopen();
            }}
          >
            {t('drivers.change')}
          </button>
        {/if}
      </p>
    {/if}
    <RaceCommands
      {snapshot}
      {devices}
      {send}
      {locked}
      fold={folds && { ...folds, open, ontoggle: () => (open = !open) }}
      {onmetrelaps}
      {onpositions}
      {ondraw}
      {drivers}
      {driverChange}
      {onleave}
      {t}
    />
  {/if}
</div>

<style>
  .view-commands {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    font-family: var(--font-view);
  }

  .view-commands :global(.commands) {
    justify-content: center;
  }

  p {
    margin: 0;
    padding: 6px 14px;
    border-radius: 10px;
    background: var(--paused-bg);
    color: var(--paused-fg);
    font-weight: 600;
    text-align: center;
  }

  a {
    color: inherit;
  }

  /* As the link of a notice, but big enough for a finger. */
  .change {
    min-height: 32px;
    padding: 4px 8px;
    border: none;
    background: none;
    color: inherit;
    font-weight: 700;
    text-decoration: underline;
  }
</style>
