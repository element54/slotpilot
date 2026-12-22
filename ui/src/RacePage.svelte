<script lang="ts">
  // The race page of race control: start lights, the race evening, the
  // setup's choices and lanes, the standings with the heat plan, the
  // keyboard shortcuts, penalties and corrections. The app's shell keeps
  // the command bar, the notices and the connection.

  import { onControlUnit } from './lib/controller';
  import BracketPanel from './BracketPanel.svelte';
  import CorrectionPanel from './CorrectionPanel.svelte';
  import EveningPanel from './EveningPanel.svelte';
  import HeatPlan from './HeatPlan.svelte';
  import LaneAssign from './LaneAssign.svelte';
  import MeetingSetup from './MeetingSetup.svelte';
  import MeetingStandings from './MeetingStandings.svelte';
  import MetreLapPanel from './MetreLapPanel.svelte';
  import MiniSetup from './MiniSetup.svelte';
  import Modal from './Modal.svelte';
  import PenaltyPanel from './PenaltyPanel.svelte';
  import PursuitPreview from './PursuitPreview.svelte';
  import ReadyPanel from './ReadyPanel.svelte';
  import RaceStandings from './RaceStandings.svelte';
  import SeriesSetup from './SeriesSetup.svelte';
  import SetupLength from './SetupLength.svelte';
  import StartLightsPanel from './StartLightsPanel.svelte';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import X from '@lucide/svelte/icons/x';
  import { failureText, type Api, type Car, type Driver, type Role, type Team } from './lib/api';
  import type { Connection } from './lib/connection.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { knockoutStatus } from './lib/knockout';
  import { laneName } from './lib/lanes';
  import { limits } from './lib/limits';
  import { Latest } from './lib/latest';
  import { heatPlanPlace } from './lib/meeting';
  import type { Page } from './lib/menu';
  import { can } from './lib/permissions';
  import type { SessionKind, Snapshot, Status } from './lib/protocol';
  import { inHeats } from './lib/raceControl';
  import type { RunNameField } from './lib/runName.svelte';
  import { lampsShown } from './lib/startLights';
  import type { Assignment } from './lib/teams';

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

  /** Whether the race is, or will be, driven in heats. */
  const heats = $derived(snapshot !== null && inHeats(snapshot));

  /** Drivers and cars to choose from for the lanes, loaded for race control
   * when the setup shows. */
  let roster = $state<{ drivers: Driver[]; teams: Team[]; cars: Car[] } | null>(null);
  /** Why the drivers, teams and cars could not be loaded. */
  let rosterError = $state<string | null>(null);
  /** An answer to an earlier request, e.g. from before the setup last
   * closed, may be out of date. */
  const rosterRequests = new Latest();
  const assigning = $derived(
    page === 'race' && snapshot?.state === 'setup' && !countingDown && can(role, 'manage_roster'),
  );
  $effect(() => {
    if (!assigning) {
      rosterRequests.drop();
      roster = null;
      rosterError = null;
      return;
    }
    const current = rosterRequests.begin();
    Promise.all([api.drivers(), api.teams(), api.cars()]).then(
      ([drivers, teams, cars]) => {
        if (!current()) return;
        roster = { drivers, teams, cars };
        rosterError = null;
      },
      (problem: unknown) => {
        if (!current()) return;
        roster = { drivers: [], teams: [], cars: [] };
        rosterError = failureText(problem, t, onloginchange);
      },
    );
  });

  function assign(index: number, assignment: Assignment) {
    connection.send({ type: 'assign_lane', lane: index, ...assignment });
  }

  const kinds: SessionKind[] = ['practice', 'qualifying', 'race', 'mini'];

  /** Who drives in the current qualifying run, or in the next one. */
  function runLabel(current: Snapshot): string | null {
    if (current.kind !== 'qualifying' || current.qualifying.lane === null) return null;
    if (current.qualifying.run.length === 0 || current.state === 'over') return null;
    const names = current.qualifying.run.map(lane).join(', ');
    const driving = current.state === 'running' || current.state === 'paused';
    return t(driving ? 'qualifying.now' : 'qualifying.next', { names });
  }
</script>

{#if snapshot?.start_lights && lampsShown(snapshot.start_lights)}
  <div class="start-lights">
    <StartLightsPanel lights={snapshot.start_lights} {t} />
  </div>
{/if}
{#if snapshot}
  <EveningPanel
    {api}
    {t}
    {role}
    evening={snapshot.evening ?? null}
    raceState={snapshot.state}
    inSetup={snapshot.state === 'setup' && !countingDown && !status?.recovery}
    {onloginchange}
  />
{/if}
{#if snapshot?.state === 'setup' && !countingDown && can(role, 'choose_profiles')}
  <section class="setup fields">
    <label>
      <span>{t('setup.kind')}</span>
      <select
        value={snapshot.kind}
        onchange={(event) =>
          connection.send({
            type: 'select_kind',
            kind: event.currentTarget.value as SessionKind,
          })}
      >
        {#each kinds as kind (kind)}
          <option value={kind}>{t(`kind.${kind}`)}</option>
        {/each}
      </select>
    </label>
    <label>
      <span>{t('setup.track')}</span>
      <select
        value={snapshot.track.id}
        onchange={(event) =>
          connection.send({ type: 'select_track', id: event.currentTarget.value })}
      >
        {#each status?.profiles.tracks ?? [] as profile (profile.id)}
          <option value={profile.id}>{profile.name}</option>
        {/each}
      </select>
    </label>
    {#if snapshot.kind === 'mini'}
      {#if status}
        <MiniSetup
          mini={status.mini}
          send={(message) => connection.send(message)}
          {t}
          controlUnit={onControlUnit(status.devices)}
        />
      {/if}
    {:else}
      <label>
        <span>{t('setup.race')}</span>
        <select
          value={snapshot.race_profile.id}
          onchange={(event) =>
            connection.send({ type: 'select_race', id: event.currentTarget.value })}
        >
          {#each status?.profiles.races ?? [] as profile (profile.id)}
            <option value={profile.id}>{profile.name}</option>
          {/each}
        </select>
      </label>
      {#if status?.setup_length && status.setup_length.kind === snapshot.kind}
        <SetupLength
          setup={status.setup_length}
          send={(message) => connection.send(message)}
          {t}
          refusals={connection.refusals}
        />
      {/if}
    {/if}
    {#if snapshot.kind !== 'practice' && snapshot.kind !== 'mini'}
      <SeriesSetup
        {api}
        {t}
        choice={snapshot.series_choice ?? null}
        onfailed={(text) => (seriesNotice = text)}
        {onloginchange}
      />
    {/if}
    {#if can(role, 'name_runs')}
      <label>
        <span>{t('setup.run_name')}</span>
        <input
          class="run-name-field"
          value={runName.text}
          oninput={(event) => runName.typed(event.currentTarget.value)}
          onchange={() => runName.commit()}
          maxlength={limits.run_name_chars}
          placeholder={t('setup.run_name_placeholder')}
        />
      </label>
    {/if}
    <button onclick={() => connection.send({ type: 'reload_profiles' })}>
      <RefreshCw />{t('action.reload_profiles')}
    </button>
  </section>
{/if}

{#if assigning && rosterError}
  <!-- The drivers, teams and cars to choose from could not be loaded. -->
  <p class="error" role="alert">{rosterError}</p>
{/if}
{#if snapshot?.meeting && heats && assigning && roster}
  <MeetingSetup
    meeting={snapshot.meeting}
    drivers={roster.drivers}
    teams={roster.teams}
    cars={roster.cars}
    send={(message) => connection.send(message)}
    {t}
  />
{:else if snapshot && assigning && roster}
  <section class="assign">
    <h2 class="section-head">{t('setup.lanes')}</h2>
    {#each snapshot.track.lanes as entry, index (index)}
      <LaneAssign
        lane={entry}
        name={laneName(snapshot.track.lanes, index, t)}
        drivers={roster.drivers}
        teams={roster.teams}
        cars={roster.cars}
        onassign={(assignment) => assign(index, assignment)}
        {t}
      />
    {/each}
    {#if roster.drivers.length === 0 && !rosterError}
      <p class="muted">{t('setup.no_drivers_yet')}</p>
    {/if}
  </section>
{/if}
{#if snapshot}
  <PursuitPreview {snapshot} {t} />
  <ReadyPanel
    {snapshot}
    canMark={can(role, 'control_race')}
    send={(message) => connection.send(message)}
    {t}
  />
{/if}

{#if snapshot}
  {@const run = runLabel(snapshot)}
  {@const planPlace = heatPlanPlace(snapshot.state, countingDown)}
  {#if planPlace === 'above'}{@render heatPlan(snapshot)}{/if}
  {@const knockout = snapshot.state === 'over' ? null : knockoutStatus(snapshot.knockout, t)}
  {#if run}
    <p class="run">{run}</p>
  {/if}
  {#if knockout}
    <p class="knockout">{knockout}</p>
  {/if}
  {#if snapshot.state === 'metre_laps' && can(role, 'control_race')}
    <MetreLapPanel {snapshot} send={(message) => connection.send(message)} {t} />
  {/if}
  <RaceStandings {snapshot} {role} {countingDown} {lane} {connection} {t} />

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

  {#if status && can(role, 'give_penalties') && snapshot.state !== 'setup' && !countingDown && snapshot.standings.length > 0}
    <PenaltyPanel
      {snapshot}
      rules={status.penalty_rules}
      name={lane}
      send={(message) => connection.send(message)}
      {t}
    />
  {/if}
  {#if can(role, 'correct_laps') && snapshot.kind !== 'practice' && snapshot.state !== 'setup' && !countingDown && snapshot.standings.length > 0}
    <CorrectionPanel {snapshot} name={lane} send={(message) => connection.send(message)} {t} />
  {/if}

  {#if planPlace === 'below'}{@render heatPlan(snapshot)}{/if}
  {#if snapshot.meeting && heats}
    <MeetingStandings meeting={snapshot.meeting} {t} />
  {/if}

  {#if canSimulate}
    <p class="hint">{t('hint.simulator', { lanes: laneCount })}</p>
  {/if}
{/if}

{#snippet heatPlan(current: Snapshot)}
  {#if current.meeting?.bracket}
    <BracketPanel meeting={current.meeting} state={current.state} {t} />
  {/if}
  {#if current.meeting && heats}
    <HeatPlan
      meeting={current.meeting}
      state={current.state}
      lanes={current.track.lanes}
      tires={current.tires}
      {t}
    />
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

  .setup {
    display: flex;
    align-items: end;
    gap: 16px;
    flex-wrap: wrap;
  }

  .setup select,
  .setup .run-name-field {
    min-width: 220px;
    font-size: var(--text-xl);
  }

  .assign {
    display: flex;
    flex-direction: column;
    gap: 8px;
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
