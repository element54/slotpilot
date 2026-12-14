<script lang="ts">
  // Race control's buttons over a race view, at the bottom of its winner
  // screen or in place of the chaos button. What the race page says in its notices stands here beside them:
  // why a start is held back, a command refused, a run to recover.
  import type { Translate } from '../lib/i18n';
  import { pageUrl } from '../lib/menu';
  import type { ClientMessage, DeviceStatus, ErrorCode, Snapshot } from '../lib/protocol';
  import { blockedBy, offeredCommands } from '../lib/raceControl';
  import RaceCommands from '../RaceCommands.svelte';

  let {
    snapshot,
    devices,
    recovery,
    error,
    send,
    locked = false,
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
    t: Translate;
  } = $props();

  const reason = $derived(
    offeredCommands(snapshot)
      .map((command) => blockedBy(command, snapshot, devices, t))
      .find((reason) => reason !== null) ?? null,
  );
</script>

<div class="view-commands" role="group" aria-label={t('nav.section.race_control')}>
  {#if error}
    <p role="alert">{t(`error.${error}`)}</p>
  {/if}
  {#if recovery}
    <p role="status"><a href={locked ? undefined : pageUrl('race')}>{t('recovery.title')}</a></p>
  {:else}
    {#if reason}
      <p role="status">{reason}</p>
    {/if}
    <RaceCommands {snapshot} {devices} {send} {locked} {t} />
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
</style>
