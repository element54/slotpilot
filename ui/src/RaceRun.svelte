<script lang="ts">
  // The race page from the start lights on: the standings with the heat
  // plan on the left; on the right what race control has to do or has done
  // (metre laps, where the cars stand between heats, the form for a penalty or a correction opened from a
  // driver's row, the list of both), the standings over all heats and the
  // race evening; a tournament bracket below over the whole width. Where
  // there is less room, one below the other, what is to be filled in first.
  // Who sees nothing on the right has the standings over the whole width.
  import BracketPanel from './BracketPanel.svelte';
  import EveningPanel from './EveningPanel.svelte';
  import HeatPlan from './HeatPlan.svelte';
  import MeetingStandings from './MeetingStandings.svelte';
  import MetreLapPanel from './MetreLapPanel.svelte';
  import { openEvening } from './lib/evening';
  import { runMetreLapDigits } from './lib/metreLaps';
  import PositionsPanel from './PositionsPanel.svelte';
  import QualifyingStandings from './QualifyingStandings.svelte';
  import RaceEntries from './RaceEntries.svelte';
  import RaceFormPanel from './RaceFormPanel.svelte';
  import RaceStandings from './RaceStandings.svelte';
  import type { Api, Role } from './lib/api';
  import type { Connection } from './lib/connection.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { heatPlanPlace, heatsOf, turnsOf } from './lib/meeting';
  import { owesMetreLaps, positionFields } from './lib/markEntry';
  import { penaltyKindsFor } from './lib/penalties';
  import { can } from './lib/permissions';
  import type { ClientMessage, Snapshot, Status } from './lib/protocol';
  import { inHeats } from './lib/raceControl';
  import {
    formFits,
    raceForm,
    runMark,
    sameRun,
    type RaceForm,
    type RaceFormKind,
    type RunMark,
  } from './lib/raceForm';

  interface Props {
    api: Api;
    connection: Connection;
    t: (key: MessageKey, params?: Params) => string;
    role: Role | null;
    snapshot: Snapshot;
    status: Status | null;
    /** The start lights count down. */
    countingDown: boolean;
    /** What the standings call a lane: its driver, else the lane's name. */
    lane: (index: number) => string;
    onloginchange: () => void;
  }

  let { api, connection, t, role, snapshot, status, countingDown, lane, onloginchange }: Props =
    $props();

  const send = (message: ClientMessage) => connection.send(message);

  const meeting = $derived(inHeats(snapshot) ? snapshot.meeting : null);
  /** The heats, or the runs of a qualifying whose drivers take turns. */
  const heats = $derived(turnsOf(snapshot) === null ? null : heatsOf(snapshot));
  const qualifying = $derived(snapshot.qualifying.plan ?? null);
  const planPlace = $derived(heatPlanPlace(snapshot.state, countingDown));

  /** What race control gives in a run of this kind. */
  const may = $derived({
    penalties: can(role, 'give_penalties') && penaltyKindsFor(snapshot.kind).length > 0,
    corrections: can(role, 'correct_laps') && snapshot.kind !== 'practice',
  });
  /** Not before the start, nor while the lights count down. */
  const giving = $derived(snapshot.state !== 'setup' && !countingDown);
  /** Not in a heat that is nobody's last: it is over by itself once the
   * cars have rolled out, and the positions come then. */
  const enteringMetreLaps = $derived(can(role, 'control_race') && owesMetreLaps(snapshot));
  const positions = $derived(
    can(role, 'control_race') && !countingDown ? positionFields(snapshot, t) : [],
  );

  let opened = $state<RaceForm | null>(null);
  /** The button that opened the form: the focus goes back there. */
  let opener: HTMLElement | null = null;
  /** The form open, as long as its row is on show. */
  const form = $derived(opened && giving && formFits(opened, snapshot) ? opened : null);

  let mark: RunMark | null = null;
  // A run begun anew, or a form whose row is gone: it does not come back.
  $effect.pre(() => {
    const now = runMark(snapshot);
    if (opened && (form === null || (mark && !sameRun(mark, now)))) opened = null;
    mark = now;
  });

  function open(kind: RaceFormKind, row: number, button: HTMLElement) {
    if (form?.kind === kind && form.lane === row) return close();
    opener = button;
    opened = raceForm(kind, row, snapshot);
  }

  function close() {
    opened = null;
    if (opener?.isConnected) opener.focus();
    opener = null;
  }

  const evening = $derived(openEvening(snapshot));
  /** Whether anything stands right of the standings. */
  const beside = $derived(
    may.penalties ||
      may.corrections ||
      enteringMetreLaps ||
      positions.length > 0 ||
      evening !== null ||
      (meeting?.standings.length ?? 0) > 0 ||
      qualifying !== null,
  );
</script>

<div class="race-run">
  <div class="columns" class:beside>
    <div class="main">
      {#if planPlace === 'above'}{@render plan()}{/if}
      <RaceStandings
        {snapshot}
        {role}
        {countingDown}
        {lane}
        {connection}
        {may}
        {giving}
        {form}
        onopen={open}
        {t}
      />
      {#if planPlace === 'below' && !meeting?.bracket}{@render plan()}{/if}
    </div>

    {#if beside}
      <div class="side">
        {#if form || enteringMetreLaps || positions.length > 0}
          <div class="act">
            {#if form}
              {#key form}
                <RaceFormPanel
                  {form}
                  {snapshot}
                  rules={status?.penalty_rules ?? null}
                  name={lane(form.lane)}
                  {send}
                  onclose={close}
                  {t}
                />
              {/key}
            {/if}
            {#if enteringMetreLaps}<MetreLapPanel {snapshot} {send} {t} />{/if}
            {#if meeting && positions.length > 0}
              <PositionsPanel
                {meeting}
                fields={positions}
                perLap={snapshot.track.marks_per_lap ?? null}
                {send}
                {t}
              />
            {/if}
          </div>
        {/if}
        <div class="rest">
          {#if meeting}<MeetingStandings
              {meeting}
              metreDigits={runMetreLapDigits(snapshot)}
              {t}
            />{/if}
          {#if qualifying}<QualifyingStandings plan={qualifying} {snapshot} {t} />{/if}
          {#if may.penalties || may.corrections}
            <RaceEntries {snapshot} {may} name={lane} {send} {t} />
          {/if}
          <EveningPanel
            {api}
            {t}
            {role}
            {evening}
            raceState={snapshot.state}
            inSetup={false}
            {onloginchange}
          />
        </div>
      </div>
    {/if}

    {#if meeting?.bracket}
      <div class="bracket">
        <BracketPanel {meeting} state={snapshot.state} {t} />
        {#if planPlace === 'below'}{@render plan()}{/if}
      </div>
    {/if}
  </div>
</div>

{#snippet plan()}
  {#if heats && heats.heats.length > 0}
    <HeatPlan meeting={heats} {snapshot} canMark={can(role, 'control_race')} {send} {t} />
  {/if}
{/snippet}

<style>
  /* A container, as the side menu takes its room or not. */
  .race-run {
    container-type: inline-size;
  }

  .columns {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .main,
  .side > div,
  .bracket {
    display: flex;
    flex-direction: column;
    gap: 18px;
    min-width: 0;
  }

  /* One below the other: what is to be filled in above the standings, the
     rest below them and the bracket. */
  .side {
    display: contents;
  }

  .act {
    order: -1;
  }

  .rest {
    order: 1;
  }

  @container (width >= 1000px) {
    .columns.beside {
      display: grid;
      grid-template-columns: minmax(0, 1fr) clamp(320px, 25cqi, 400px);
      align-items: start;
    }

    .side {
      display: flex;
      flex-direction: column;
      gap: 18px;
    }

    .bracket {
      grid-column: 1 / -1;
    }
  }
</style>
