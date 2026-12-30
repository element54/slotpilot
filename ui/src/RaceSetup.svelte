<script lang="ts">
  // The race page before the start: on the left what is driven (kind,
  // profiles, length, series, name) and the race evening, on the right who
  // drives (the list of drivers, on the lanes or in a race in heats), below both the
  // heats over the whole width. Where there is less room, one below the
  // other, the race evening last. Who may not choose sees the rest as text.

  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import BracketPanel from './BracketPanel.svelte';
  import EveningPanel from './EveningPanel.svelte';
  import HeatPlan from './HeatPlan.svelte';
  import IconButton from './IconButton.svelte';
  import LaneSetup from './LaneSetup.svelte';
  import MeetingSetup from './MeetingSetup.svelte';
  import MiniSetup from './MiniSetup.svelte';
  import SetupLength from './SetupLength.svelte';
  import { failureText, type Api, type Role } from './lib/api';
  import type { Connection } from './lib/connection.svelte';
  import { askNamesake } from './lib/confirm';
  import { onControlUnit } from './lib/controller';
  import { openEvening } from './lib/evening';
  import type { Roster } from './lib/field';
  import { enterGuest, namesakesOf } from './lib/guests';
  import type { MessageKey, Params } from './lib/i18n';
  import { Latest } from './lib/latest';
  import { limits } from './lib/limits';
  import { can } from './lib/permissions';
  import type { ClientMessage, SessionKind, Snapshot, Status } from './lib/protocol';
  import { heatsOf } from './lib/meeting';
  import { inHeats } from './lib/raceControl';
  import type { RunNameField } from './lib/runName.svelte';

  interface Props {
    api: Api;
    connection: Connection;
    t: (key: MessageKey, params?: Params) => string;
    role: Role | null;
    /** Whether the race page itself shows, not one that falls back to it:
     * only then are the drivers and cars to choose from loaded. */
    choosing: boolean;
    snapshot: Snapshot;
    status: Status | null;
    /** The name of the next run. */
    runName: RunNameField;
    onloginchange: () => void;
  }

  let { api, connection, t, role, choosing, snapshot, status, runName, onloginchange }: Props =
    $props();

  const send = (message: ClientMessage) => connection.send(message);

  /** Drivers and cars to choose from; `null` until they are loaded, and
   * for who may not choose. */
  let roster = $state<Roster | null>(null);
  /** Why the drivers, teams and cars could not be loaded. */
  let rosterError = $state<string | null>(null);
  /** An answer to an earlier request may be out of date. */
  const rosterRequests = new Latest();
  const assigning = $derived(choosing && can(role, 'manage_roster'));
  /** Changes with every driver, team or car made, changed or deleted,
   * also in another browser. */
  const revision = $derived(status?.roster_revision);
  $effect(() => {
    void revision;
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
        // The rows go on telling who drives.
        roster = null;
        rosterError = failureText(problem, t, onloginchange);
      },
    );
    return () => rosterRequests.drop();
  });

  /** Why a guest could not be entered, until the next one is. */
  let guestError = $state<string | null>(null);
  /** The names are entered one after the other, so that one typed twice
   * finds the guest made the first time. */
  let entering: Promise<unknown> = Promise.resolve();

  function enter(name: string, taken: readonly number[]): Promise<number | null> {
    const entered = entering.then(async () => {
      guestError = null;
      try {
        const found = await enterGuest(name, api, (drivers) =>
          askNamesake(t, name.trim(), namesakesOf(name, drivers, taken, t)),
        );
        if (found === null) return null;
        // In the lists at once, not only when they are loaded again.
        if (roster) roster = { ...roster, drivers: found.drivers };
        return found.driver.id;
      } catch (problem) {
        guestError = failureText(problem, t, onloginchange);
        return null;
      }
    });
    entering = entered;
    return entered;
  }

  /** Changes when a choice sent may not have been taken. */
  const resync = $derived(`${connection.refusals} ${connection.connected}`);

  const kinds: SessionKind[] = ['practice', 'qualifying', 'race', 'mini'];
  const mini = $derived(snapshot.kind === 'mini');
  /** The race in heats about to start. */
  const meeting = $derived(inHeats(snapshot) ? snapshot.meeting : null);
  /** The groups or drivers of a qualifying whose drivers take turns. */
  const qualifying = $derived(
    snapshot.kind === 'qualifying' && snapshot.qualifying.plan ? heatsOf(snapshot) : null,
  );
  /** The list of drivers, the same for every kind of run. */
  const field = $derived(status?.field ?? []);
  const canMark = $derived(can(role, 'control_race'));
  const mayChoose = $derived(can(role, 'choose_profiles'));
  const evening = $derived(openEvening(snapshot));
  /** Whether anything stands left of the drivers. */
  const beside = $derived(mayChoose || evening !== null || can(role, 'manage_evenings'));
</script>

<div class="race-setup">
  <div class="columns" class:beside>
    {#if mayChoose}
      <section class="panel wide race">
        <div class="panel-head"><h2>{t('nav.race')}</h2></div>
        <div class="form field-grid">
          <label class:full={mini}>
            <span>{t('setup.kind')}</span>
            <select
              value={snapshot.kind}
              onchange={(event) =>
                send({ type: 'select_kind', kind: event.currentTarget.value as SessionKind })}
            >
              {#each kinds as kind (kind)}
                <option value={kind}>{t(`kind.${kind}`)}</option>
              {/each}
            </select>
          </label>
          <!-- Reloading stands beside the race profile; a mini race has none. -->
          <div class="with-button" class:full={mini}>
            <label>
              <span>{t('setup.track')}</span>
              <select
                value={snapshot.track.id}
                onchange={(event) => send({ type: 'select_track', id: event.currentTarget.value })}
              >
                {#each status?.profiles.tracks ?? [] as profile (profile.id)}
                  <option value={profile.id}>{profile.name}</option>
                {/each}
              </select>
            </label>
            {#if mini}{@render reload()}{/if}
          </div>
          {#if mini}
            {#if status}
              <MiniSetup
                mini={status.mini}
                {send}
                {t}
                controlUnit={onControlUnit(status.devices)}
              />
            {/if}
          {:else}
            <div class="with-button full">
              <label>
                <span>{t('setup.race')}</span>
                <select
                  value={snapshot.race_profile.id}
                  onchange={(event) => send({ type: 'select_race', id: event.currentTarget.value })}
                >
                  {#each status?.profiles.races ?? [] as profile (profile.id)}
                    <option value={profile.id}>{profile.name}</option>
                  {/each}
                </select>
              </label>
              {@render reload()}
            </div>
            {#if status?.setup_length && status.setup_length.kind === snapshot.kind}
              <SetupLength setup={status.setup_length} {send} {t} refusals={connection.refusals} />
            {/if}
          {/if}
          {#if can(role, 'name_runs')}
            <label class="full">
              <span>{t('setup.run_name')}</span>
              <input
                value={runName.text}
                oninput={(event) => runName.typed(event.currentTarget.value)}
                onchange={() => runName.commit()}
                maxlength={limits.run_name_chars}
                placeholder={t('setup.run_name_placeholder')}
              />
            </label>
          {/if}
        </div>
      </section>
    {/if}

    <div class="drivers">
      {#if assigning && rosterError}
        <!-- The drivers, teams and cars to choose from could not be loaded. -->
        <p class="error" role="alert">{rosterError}</p>
      {/if}
      {#if assigning && guestError}
        <p class="error" role="alert">{guestError}</p>
      {/if}
      {#if meeting || qualifying}
        <MeetingSetup {meeting} {field} {roster} {enter} {send} {t} />
      {:else}
        <LaneSetup {snapshot} {field} {roster} {canMark} {enter} {resync} {send} {t} />
      {/if}
    </div>

    {#if meeting}
      <div class="heats">
        {#if meeting.bracket}
          <BracketPanel {meeting} state={snapshot.state} {t} />
        {/if}
        <!-- Without drivers there are no heats, as the box above says. -->
        {#if meeting.heats.length > 0}
          <HeatPlan {meeting} {snapshot} {canMark} {send} {t} />
        {/if}
      </div>
    {/if}

    {#if qualifying && qualifying.heats.length > 0}
      <div class="heats">
        <HeatPlan meeting={qualifying} {snapshot} {canMark} order={roster !== null} {send} {t} />
      </div>
    {/if}

    <div class="evening">
      <EveningPanel
        {api}
        {t}
        {role}
        {evening}
        raceState={snapshot.state}
        inSetup={!status?.recovery}
        {onloginchange}
      />
    </div>
  </div>
</div>

{#snippet reload()}
  <IconButton
    icon={RefreshCw}
    label={t('action.reload_profiles')}
    onclick={() => send({ type: 'reload_profiles' })}
  />
{/snippet}

<style>
  /* A container, as the side menu takes its room or not. */
  .race-setup {
    container-type: inline-size;
  }

  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 18px;
    align-items: start;
  }

  .drivers,
  .heats {
    display: flex;
    flex-direction: column;
    gap: 18px;
    min-width: 0;
  }

  /* Nothing to begin and no evening under way. */
  .evening:empty {
    display: none;
  }

  /* The race and below it the evening, beside the drivers however many
     lanes there are; the heats below both. */
  @container (width >= 1000px) {
    .columns.beside {
      grid-template-columns: clamp(340px, 28cqi, 460px) minmax(0, 1fr);
      grid-template-rows: auto 1fr;
    }

    .beside > .race {
      grid-area: 1 / 1;
    }

    .beside > .evening {
      grid-area: 2 / 1;
    }

    /* Without the choices the evening begins at the top. */
    .beside > .evening:not(.race ~ .evening) {
      grid-row: 1 / span 2;
    }

    .beside > .drivers {
      grid-area: 1 / 2 / span 2;
    }

    .beside > .heats {
      grid-area: 3 / 1 / auto / -1;
    }
  }
</style>
