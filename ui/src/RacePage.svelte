<script lang="ts">
  // The race page of race control: start lights, then before the start the
  // setup (RaceSetup.svelte), from the start on the run (RaceRun.svelte);
  // and the keyboard shortcuts. The app's shell keeps the command bar, the
  // notices and the connection.

  import Modal from './Modal.svelte';
  import RaceRun from './RaceRun.svelte';
  import RaceSetup from './RaceSetup.svelte';
  import StartLightsPanel from './StartLightsPanel.svelte';
  import X from '@lucide/svelte/icons/x';
  import { qualifyingNow } from './lib/session';
  import type { Api, Role } from './lib/api';
  import type { Connection } from './lib/connection.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { knockoutStatus } from './lib/knockout';
  import type { Page } from './lib/menu';
  import { can } from './lib/permissions';
  import type { Snapshot, Status } from './lib/protocol';
  import type { RunNameField } from './lib/runName.svelte';
  import { lampsShown } from './lib/startLights';

  interface Props {
    api: Api;
    connection: Connection;
    t: (key: MessageKey, params?: Params) => string;
    role: Role | null;
    /** The page shown: the race page, or one that falls back to it. */
    page: Page;
    snapshot: Snapshot | null;
    status: Status | null;
    /** The start lights count down: setup is closed, a pause calls it off. */
    countingDown: boolean;
    /** Simulated passes and chaos buttons, only while the simulator is the
     * controller. */
    canSimulate: boolean;
    laneCount: number;
    /** What the standings call a lane: its driver, else the lane's name. */
    lane: (index: number) => string;
    /** The name of the next run, as the field in setup has it. */
    runName: RunNameField;
    /** The list of keyboard shortcuts, opened with `?`. */
    helpOpen: boolean;
    /** Why the series could not be chosen in setup, until chosen again. */
    seriesNotice: string | null;
    onloginchange: () => void;
  }

  let {
    api,
    connection,
    t,
    role,
    page,
    snapshot,
    status,
    countingDown,
    canSimulate,
    laneCount,
    lane,
    runName,
    helpOpen = $bindable(),
    seriesNotice = $bindable(),
    onloginchange,
  }: Props = $props();

  /** Before the start; the start lights counting down close setup. */
  const inSetup = $derived(snapshot?.state === 'setup' && !countingDown);

  /** Who drives in the current qualifying run, or in the next one. */
  function runLabel(current: Snapshot): string | null {
    if (current.kind !== 'qualifying' || current.qualifying.lane === null) return null;
    if (current.state === 'over') return null;
    const names = qualifyingNow(current, lane).join(', ');
    if (names === '') return null;
    const driving = current.state === 'running' || current.state === 'paused';
    return t(driving ? 'qualifying.now' : 'qualifying.next', { names });
  }
</script>

{#if snapshot?.start_lights && lampsShown(snapshot.start_lights)}
  <div class="start-lights">
    <StartLightsPanel lights={snapshot.start_lights} {t} />
  </div>
{/if}
{#if snapshot && inSetup}
  {@render standing(snapshot)}
  <RaceSetup
    {api}
    {connection}
    {t}
    {role}
    choosing={page === 'race'}
    {snapshot}
    {status}
    {runName}
    bind:seriesNotice
    {onloginchange}
  />
{:else if snapshot}
  {@render standing(snapshot)}
  <RaceRun
    {api}
    {connection}
    {t}
    {role}
    {snapshot}
    {status}
    {countingDown}
    {lane}
    {onloginchange}
  />
{/if}

{#if snapshot}
  {#if can(role, 'control_race') && helpOpen}
    <Modal title={t('shortcuts.title')} onclose={() => (helpOpen = false)}>
      <dl class="shortcuts">
        <dt><kbd>{t('key.enter')}</kbd></dt>
        <dd>{t('shortcuts.start')}</dd>
        <dt><kbd>{t('key.space')}</kbd></dt>
        <dd>{t('shortcuts.pause_resume')}</dd>
        <dt><kbd>{t('key.escape')}</kbd></dt>
        <dd>{t('shortcuts.pause')}</dd>
        {#if canSimulate}
          <dt><kbd>1</kbd>–<kbd>{laneCount}</kbd></dt>
          <dd>{t('shortcuts.simulate')}</dd>
          <dt><kbd>{t('key.shift')}</kbd>+<kbd>1</kbd>–<kbd>{laneCount}</kbd></dt>
          <dd>{t('shortcuts.simulate_chaos')}</dd>
          <dt><kbd>{t('key.shift')}</kbd>+<kbd>0</kbd></dt>
          <dd>{t('shortcuts.simulate_chaos_general')}</dd>
          <dt><kbd>{t('key.sector_keys')}</kbd></dt>
          <dd>{t('shortcuts.simulate_sector', { lanes: laneCount })}</dd>
          <dt><kbd>S</kbd></dt>
          <dd>{t('shortcuts.simulate_start_button')}</dd>
          <dt><kbd>{t('key.ready_keys')}</kbd></dt>
          <dd>{t('shortcuts.simulate_ready', { lanes: laneCount })}</dd>
          {#if snapshot?.track.lanes.some((lane) => lane.refuel === 'sensor' || lane.refuel === 'zone')}
            <dt><kbd>{t('key.alt')}</kbd>+<kbd>1</kbd>–<kbd>{laneCount}</kbd></dt>
            <dd>{t('shortcuts.simulate_refuel')}</dd>
          {/if}
        {/if}
        <dt><kbd>?</kbd></dt>
        <dd>{t('shortcuts.help')}</dd>
      </dl>
      <p class="hint">{t('shortcuts.none_for')}</p>
      <div class="buttons">
        <button type="button" class="primary" onclick={() => (helpOpen = false)}>
          <X />{t('action.close')}
        </button>
      </div>
    </Modal>
  {/if}

  {#if canSimulate}
    <p class="hint">{t('hint.simulator', { lanes: laneCount })}</p>
  {/if}
{/if}

{#snippet standing(current: Snapshot)}
  {@const run = runLabel(current)}
  {@const knockout = current.state === 'over' ? null : knockoutStatus(current.knockout, t)}
  {#if run}
    <p class="run">{run}</p>
  {/if}
  {#if knockout}
    <p class="knockout">{knockout}</p>
  {/if}
{/snippet}

<style>
  .run {
    margin: 0;
    font-size: var(--text-xl);
    font-weight: 600;
  }

  .start-lights {
    display: flex;
    justify-content: center;
    margin: 0 0 16px;
  }

  .knockout {
    margin: 0;
    font-size: var(--text-lg);
    font-weight: 600;
    color: var(--highlight);
  }

  .shortcuts {
    margin: 0 0 16px;
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 10px 16px;
    align-items: baseline;
  }

  .shortcuts dt {
    white-space: nowrap;
  }

  .shortcuts dd {
    margin: 0;
  }
</style>
