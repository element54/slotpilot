<script lang="ts">
  // Hands team cars to other drivers over a race view, while the cars go on
  // behind it: a row per lane with a team, each driver a large button, the
  // one at the controller marked in the same place. With one such lane it
  // closes once the change is in, else it stays for the next. The space bar
  // stops the race here too, wherever the focus is, and never picks a driver.
  import Modal from '../Modal.svelte';
  import type { Connection } from '../lib/connection.svelte';
  import { spaceBehindDialog, type DriverChangeLane } from '../lib/driverChange';
  import type { Translate } from '../lib/i18n';
  import { laneNumber } from '../lib/lanes';
  import type { Snapshot } from '../lib/protocol';
  import { giveCommand } from '../lib/raceControl';

  let {
    lanes,
    snapshot,
    connection,
    onclose,
    t,
  }: {
    /** The lanes whose driver can change (`driverChangeLanes`). */
    lanes: readonly DriverChangeLane[];
    snapshot: Snapshot;
    connection: Connection;
    onclose: () => void;
    t: Translate;
  } = $props();

  /** The second tap of a double tap on the button that opened it picks
   * nobody. */
  const SETTLE_MS = 300;
  /** How long the new driver shows before it closes by itself. */
  const SHOWN_MS = 400;
  const opened = performance.now();

  const id = $props.id();
  /** Has the focus at first and after a change, so that no driver has it. */
  let list: HTMLElement;
  /** The driver chosen here last. */
  let chosen = $state<number | null>(null);
  const done = $derived(
    chosen !== null &&
      lanes.length === 1 &&
      lanes[0].drivers.some((driver) => driver.drives && driver.id === chosen),
  );
  $effect(() => {
    if (!done) return;
    const timer = setTimeout(() => onclose(), SHOWN_MS);
    return () => clearTimeout(timer);
  });

  function choose(lane: number, driver: number) {
    if (performance.now() - opened < SETTLE_MS) return;
    chosen = driver;
    list.focus(); // The button goes.
    connection.send({ type: 'change_driver', lane, driver });
  }

  function space(event: KeyboardEvent) {
    const does = spaceBehindDialog(event, snapshot);
    if (does === null) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.type === 'keydown' && does === 'stop') {
      void giveCommand('pause', snapshot, (message) => connection.send(message), t);
    }
  }
</script>

<svelte:window onkeydowncapture={space} onkeyupcapture={space} />

<Modal
  kind="modal driver-change-dialog"
  title={t('driver_change.title')}
  {onclose}
  initialFocus={() => list}
>
  <div class="list" tabindex="-1" bind:this={list}>
    {#each lanes as { lane, color, team, drivers, change } (lane)}
      <div
        class="lane"
        class:due={change?.due}
        role="group"
        aria-labelledby="{id}-{lane}"
        style:--lane-color={color}
      >
        <span class="lane-swatch" role="img" aria-label={laneNumber(t, lane + 1)}>{lane + 1}</span>
        <div class="team">
          <strong id="{id}-{lane}">{team}</strong>
          {#if change}<span class="change">{change.text}</span>{/if}
        </div>
        <div class="drivers">
          {#each drivers as driver (driver.id)}
            {#if driver.drives}
              <div class="driver drives">
                <span class="name">{driver.name}</span>
                <small>{t('race.at_controller')}</small>
              </div>
            {:else}
              <button
                class="driver"
                class:next={driver.next}
                onclick={() => choose(lane, driver.id)}
              >
                <span class="name">{driver.name}</span>
              </button>
            {/if}
          {/each}
        </div>
      </div>
    {/each}
  </div>
  {#if !connection.connected}
    <p class="error" role="alert">{t('connection.lost')}</p>
  {:else if connection.error}
    <p class="error" role="alert">{t(`error.${connection.error}`)}</p>
  {/if}
  <div class="buttons">
    <button type="button" class="primary" onclick={onclose}>{t('action.close')}</button>
  </div>
</Modal>

<style>
  /* As the drivers' (DriversDialog.svelte): the button always in sight, only
     the lanes scroll, and never the page behind. */
  :global(dialog.modal.driver-change-dialog) {
    width: min(1040px, calc(100vw - 32px));
    max-width: none;
    max-height: calc(100dvh - 32px);
    overflow: hidden;
  }

  :global(dialog.modal.driver-change-dialog[open]) {
    display: flex;
    flex-direction: column;
  }

  .list {
    flex: 0 1 auto;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    outline: none;
  }

  .error {
    margin: 12px 0 0;
  }

  .lane {
    display: grid;
    grid-template-columns: auto minmax(0, 12em) minmax(0, 1fr);
    align-items: center;
    gap: 6px 12px;
    padding: 6px 8px;
    border-radius: 12px;
  }

  .lane + .lane {
    margin-top: 4px;
  }

  .lane.due {
    background: var(--paused-bg);
    color: var(--paused-fg);
  }

  .lane-swatch {
    width: 40px;
    height: 40px;
    font-size: var(--text-xl);
  }

  .team {
    display: flex;
    flex-direction: column;
    overflow-wrap: anywhere;
    line-height: 1.25;
  }

  .change {
    font-size: var(--text-md);
    font-variant-numeric: tabular-nums;
  }

  .drivers {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    gap: 6px;
  }

  /* Big enough to hit on a tablet without looking twice. */
  .driver {
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-width: 0;
    min-height: 56px;
    padding: 4px 10px;
    border-radius: 12px;
    font-size: var(--text-lg);
    font-weight: 700;
    line-height: 1.2;
    text-align: center;
  }

  /* A long name takes three lines and no more. */
  .name {
    display: -webkit-box;
    max-width: 100%;
    overflow: hidden;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }

  .drives {
    border: 1px solid var(--running-fg);
    background: var(--running-bg);
    color: var(--running-fg);
  }

  .drives small {
    font-weight: 600;
  }

  .next {
    border: 2px solid var(--accent);
  }

  .due .next {
    background: var(--accent);
    color: var(--accent-fg);
  }

  .buttons {
    margin-top: 12px;
  }

  @media (max-width: 640px), (max-height: 500px) {
    :global(dialog.modal.driver-change-dialog) {
      width: calc(100vw - 12px);
      max-height: calc(100dvh - 12px);
      padding: 12px;
    }
  }

  @media (max-width: 800px) {
    .lane {
      grid-template-columns: auto minmax(0, 1fr);
    }

    .drivers {
      grid-column: 1 / -1;
      grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    }
  }
</style>
