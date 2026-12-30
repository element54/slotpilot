<script lang="ts">
  // Who drives, changed over a race view: the race page's list of drivers
  // (RaceDrivers.svelte) in a dialog. The view goes on behind it. In a
  // practice it says whether that runs or was paused, by chaos too, and it
  // says what the race page has in its notices: a change refused, the
  // connection lost. The space bar stops a practice here too, unless a field
  // has the focus. The page closes it once nothing can be changed.
  import Modal from '../Modal.svelte';
  import RaceDrivers from '../RaceDrivers.svelte';
  import type { Api, Role } from '../lib/api';
  import { raceStatus } from '../lib/blocks/status';
  import type { Connection } from '../lib/connection.svelte';
  import { spaceBehindDialog } from '../lib/driverChange';
  import type { Translate } from '../lib/i18n';
  import type { Snapshot } from '../lib/protocol';
  import { giveCommand } from '../lib/raceControl';
  import StateBadge from './StateBadge.svelte';

  let {
    api,
    connection,
    snapshot,
    role,
    onclose,
    onloginchange,
    t,
  }: {
    api: Api;
    connection: Connection;
    snapshot: Snapshot;
    role: Role | null;
    /** `byKey`: by a key on its button. */
    onclose: (byKey: boolean) => void;
    onloginchange: () => void;
    t: Translate;
  } = $props();

  const status = $derived(raceStatus(snapshot));
  /** The focus begins at the list, not in a field: that would bring out
   * the keyboard of a tablet. */
  let list: HTMLElement;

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
  kind="modal drivers-dialog"
  label={t('drivers.open')}
  onclose={() => onclose(false)}
  initialFocus={() => list}
>
  <div class="list" tabindex="-1" bind:this={list}>
    <RaceDrivers
      {api}
      {connection}
      {snapshot}
      status={connection.status}
      {role}
      {onloginchange}
      {t}
    />
  </div>
  {#if !connection.connected}
    <p class="error" role="alert">{t('connection.lost')}</p>
  {:else if connection.error}
    <p class="error" role="alert">{t(`error.${connection.error}`)}</p>
  {/if}
  <div class="buttons">
    {#if snapshot.state !== 'setup'}
      <span class="state" role="status">
        <StateBadge text={t(status.key)} tone={status.tone} />
      </span>
    {/if}
    <button type="button" class="primary" onclick={(event) => onclose(event.detail === 0)}>
      {t('action.close')}
    </button>
  </div>
</Modal>

<style>
  /* As wide as the list needs, the button always in sight: only the list
     scrolls, and never the page behind it. */
  :global(dialog.modal.drivers-dialog) {
    width: min(1040px, calc(100vw - 32px));
    max-width: none;
    max-height: calc(100dvh - 32px);
    padding: 0;
    overflow: hidden;
  }

  :global(dialog.modal.drivers-dialog[open]) {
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

  /* The dialog is the panel. */
  .list :global(.panel) {
    border-radius: 0;
  }

  .list :global(.panel p),
  .list :global(.error) {
    margin: 0;
  }

  .error {
    margin: 0 20px 12px;
  }

  .buttons {
    align-items: center;
    padding: 12px 20px;
    border-top: 1px solid var(--border);
  }

  .state {
    margin-inline-end: auto;
    --dot: 10px;
  }

  @media (max-width: 640px), (max-height: 500px) {
    :global(dialog.modal.drivers-dialog) {
      width: calc(100vw - 12px);
      max-height: calc(100dvh - 12px);
    }

    .list :global(.panel) {
      padding: 14px 12px;
    }

    .buttons {
      padding: 8px 12px;
    }
  }
</style>
