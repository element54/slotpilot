<script lang="ts">
  // Who drives, for race control to change: the list of drivers in setup
  // and during a practice, on the race page (RaceSetup.svelte,
  // RaceRun.svelte) and in the dialog of the race views (DriversDialog.svelte),
  // with the drivers and cars to choose from and the guests entered. By lane
  // (LaneSetup.svelte), or everyone in a race in heats and a qualifying by
  // turns (MeetingSetup.svelte).
  import { untrack } from 'svelte';
  import LaneSetup from './LaneSetup.svelte';
  import MeetingSetup from './MeetingSetup.svelte';
  import { failureText, type Api, type Role } from './lib/api';
  import type { Connection } from './lib/connection.svelte';
  import type { Translate } from './lib/i18n';
  import { turnsOf } from './lib/meeting';
  import { can } from './lib/permissions';
  import type { ClientMessage, Snapshot, Status } from './lib/protocol';
  import { RosterChoice } from './lib/rosterChoice.svelte';

  let {
    api,
    connection,
    snapshot,
    status,
    role,
    choosing = true,
    onloginchange,
    t,
  }: {
    api: Api;
    connection: Connection;
    snapshot: Snapshot;
    status: Status | null;
    role: Role | null;
    /** Whether the drivers and cars to choose from are loaded, for who may
     * choose; else the rows are text. */
    choosing?: boolean;
    onloginchange: () => void;
    t: Translate;
  } = $props();

  const send = (message: ClientMessage) => connection.send(message);

  const assigning = $derived(choosing && can(role, 'manage_roster'));
  const choices = new RosterChoice(
    untrack(() => api),
    (key, params) => t(key, params),
    (reason) => failureText(reason, t, onloginchange),
  );
  choices.follow(
    () => assigning,
    () => status?.roster_revision,
  );
  const { enter } = choices;
  const roster = $derived(choices.roster);

  /** The list of drivers, the same for every kind of run. */
  const field = $derived(status?.field ?? []);
  /** A practice is under way. */
  const driving = $derived(snapshot.state !== 'setup');
  /** Changes when a choice sent may not have been taken. */
  const resync = $derived(`${connection.refusals} ${connection.connected}`);
</script>

{#if assigning && choices.error}
  <!-- They could not be loaded, or a guest not be entered. -->
  <p class="error" role="alert">{choices.error}</p>
{/if}
{#if turnsOf(snapshot) !== null}
  {@const meeting = snapshot.kind === 'race' ? snapshot.meeting : null}
  <MeetingSetup {meeting} {field} {roster} {enter} {send} {t} />
{:else}
  <LaneSetup
    {snapshot}
    {field}
    {roster}
    {enter}
    {resync}
    canMark={!driving && can(role, 'control_race')}
    {driving}
    {send}
    {t}
  />
{/if}
