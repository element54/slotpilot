<script lang="ts">
  import AccountPage from './AccountPage.svelte'
  import AuthForm from './AuthForm.svelte'
  import FuelBar from './FuelBar.svelte'
  import MeetingPanel from './MeetingPanel.svelte'
  import MeetingSetup from './MeetingSetup.svelte'
  import ProfilesPage from './ProfilesPage.svelte'
  import ResultsPage from './ResultsPage.svelte'
  import RosterPage from './RosterPage.svelte'
  import { Api, type Car, type Driver, type Me } from './lib/api'
  import { announcementText } from './lib/announcements'
  import { commandLabel, commandsFor } from './lib/commands'
  import { Connection, serviceUrl } from './lib/connection.svelte'
  import { formatLapTime, formatRaceClock } from './lib/format'
  import { formatWhen } from './lib/results'
  import {
    detectLanguage,
    languages,
    translate,
    type Language,
    type MessageKey,
    type Params,
  } from './lib/i18n'
  import { laneLabel, laneName } from './lib/lanes'
  import { can, roleOf } from './lib/permissions'
  import { SimKeys } from './lib/simkeys'
  import { heatLabel } from './lib/meeting'
  import { gapLabel, sessionLabel } from './lib/session'
  import type {
    Announcement,
    RaceCommand as Command,
    SessionKind,
    Snapshot,
  } from './lib/protocol'
  import { initialTheme, type Theme } from './lib/theme'

  const connection = new Connection(serviceUrl(window.location))
  const api = new Api()

  /** The login of this browser; `null` until the service answered. */
  let me = $state<Me | null>(null)
  /** What the page shows: the race, the login form, the account page, or
   * drivers and cars, or the profiles. */
  let view = $state<'race' | 'login' | 'account' | 'roster' | 'profiles' | 'results'>('race')
  const role = $derived(roleOf(me))

  async function refreshLogin() {
    try {
      me = await api.me()
    } catch {
      // The service is unreachable: keep the last state; the live
      // connection shows that it is lost.
    }
    if (me?.state !== 'logged_in' && (view === 'account' || view === 'roster' || view === 'profiles'))
      view = 'race'
  }
  void refreshLogin()

  /** The login changed: the live connection carries the login it was
   * opened with, so open a new one. */
  function loginChanged(next: Me) {
    me = next
    view = 'race'
    connection.reconnect()
  }

  async function logout() {
    try {
      await api.logout()
    } finally {
      loginChanged({ state: 'logged_out' })
      void refreshLogin()
    }
  }

  /** The login may have changed elsewhere (expired, own role or user
   * changed): ask the service and open a new live connection. */
  async function recheckLogin() {
    await refreshLogin()
    connection.reconnect()
  }

  $effect(() => {
    // A refused change may mean the login has expired.
    if (connection.error === 'unauthorized') void refreshLogin()
  })

  let language = $state<Language>(
    detectLanguage(localStorage.getItem('language'), navigator.languages),
  )
  let theme = $state<Theme>(
    initialTheme(
      localStorage.getItem('theme'),
      window.matchMedia('(prefers-color-scheme: dark)').matches,
    ),
  )

  $effect(() => {
    document.documentElement.lang = language
    localStorage.setItem('language', language)
  })
  $effect(() => {
    document.documentElement.dataset.theme = theme
    localStorage.setItem('theme', theme)
  })

  const t = (key: MessageKey, params?: Params) => translate(language, key, params)

  const snapshot = $derived(connection.snapshot)
  const laneCount = $derived(snapshot?.track.lanes.length ?? 0)
  /** Whether the race is, or will be, driven in heats. */
  const heats = $derived(snapshot?.kind === 'race' && snapshot.meeting !== null)
  /** Whether the standings show tanks: in a race whose profile uses fuel. */
  const withFuel = $derived(snapshot?.kind === 'race' && snapshot.fuel)

  const laneNumber = (number: number) => t('lane.name', { number })

  /** What the standings call a lane: its driver, else the lane's name. */
  function lane(index: number): string {
    return laneLabel(snapshot?.track.lanes ?? [], index, laneNumber)
  }

  /** Drivers and cars to choose from for the lanes, loaded for race control
   * when the setup shows. */
  let roster = $state<{ drivers: Driver[]; cars: Car[] } | null>(null)
  const assigning = $derived(
    view === 'race' && snapshot?.state === 'setup' && can(role, 'manage_roster'),
  )
  $effect(() => {
    if (!assigning) {
      roster = null
      return
    }
    void Promise.all([api.drivers(), api.cars()])
      .then(([drivers, cars]) => (roster = { drivers, cars }))
      .catch(() => (roster = { drivers: [], cars: [] }))
  })

  function assign(index: number, driver: number | null, car: number | null) {
    connection.send({ type: 'assign_lane', lane: index, driver, car })
  }

  /** A select's value as an id; empty means none. */
  const idOf = (value: string) => (value === '' ? null : Number(value))

  const kinds: SessionKind[] = ['practice', 'qualifying', 'race']

  /** Race events shown as short notices, newest last. */
  const ANNOUNCEMENT_SHOWN_MS = 5_000
  const ANNOUNCEMENTS_SHOWN = 4
  let notices = $state<{ id: number; text: string }[]>([])
  let nextNotice = 0

  function announce(events: Announcement[]) {
    for (const event of events) {
      const text = announcementText(event, lane, t, undefined, snapshot?.kind)
      if (text === null) continue
      const id = nextNotice++
      notices = [...notices, { id, text }].slice(-ANNOUNCEMENTS_SHOWN)
      setTimeout(() => (notices = notices.filter((notice) => notice.id !== id)), ANNOUNCEMENT_SHOWN_MS)
    }
  }
  connection.onannouncements = announce

  /** Commands that lose the current standings or close the race. */
  const confirmations: Partial<Record<Command, MessageKey>> = {
    end: 'confirm.end',
    discard: 'confirm.discard',
    discard_heat: 'confirm.discard_heat',
    restart: 'confirm.restart',
  }

  function give(command: Command) {
    const question = confirmations[command]
    const kind = t(`kind.noun.${snapshot?.kind ?? 'race'}`)
    if (question && !window.confirm(t(question, { kind }))) return
    connection.send({ type: command })
  }

  /** Who drives in the current qualifying run, or in the next one. */
  function runLabel(current: Snapshot): string | null {
    if (current.kind !== 'qualifying' || current.qualifying.lane === null) return null
    if (current.qualifying.run.length === 0 || current.state === 'over') return null
    const names = current.qualifying.run.map(lane).join(', ')
    const driving = current.state === 'running' || current.state === 'paused'
    return t(driving ? 'qualifying.now' : 'qualifying.next', { names })
  }

  const simKeys = new SimKeys()

  function onkeydown(event: KeyboardEvent) {
    if (!snapshot || view !== 'race' || event.ctrlKey || event.metaKey || event.altKey) return
    if (event.target instanceof HTMLInputElement) return
    const digit = Number(event.key)
    if (Number.isInteger(digit) && digit >= 1 && digit <= laneCount) {
      const message = can(role, 'simulate') ? simKeys.down(event.key, laneCount) : null
      if (message) connection.send(message)
    } else if (event.key === ' ' && can(role, 'control_race')) {
      event.preventDefault()
      if (snapshot.state === 'running') connection.send({ type: 'pause' })
      if (snapshot.state === 'paused') connection.send({ type: 'resume' })
    }
  }
</script>

<svelte:window
  {onkeydown}
  onkeyup={(event) => {
    const message = simKeys.up(event.key, laneCount)
    if (message) connection.send(message)
  }}
  onblur={() => simKeys.releaseAll().forEach((message) => connection.send(message))}
/>

<main>
  <header>
    <div class="brand">Slot<span>Pilot</span></div>
    {#if snapshot}
      <div class="mode">
        {[snapshot.track.name, sessionLabel(snapshot, t), heatLabel(snapshot.meeting, snapshot.state, t)]
          .filter(Boolean)
          .join(' · ')}
      </div>
      <div class="status status-{snapshot.state}">{t(`status.${snapshot.state}`)}</div>
      <div class="clock">{formatRaceClock(snapshot.elapsed_ms)}</div>
    {/if}
    <div class="settings">
      <a class="button" href="?view">{t('nav.views')}</a>
      <label>
        <span class="visually-hidden">{t('settings.language')}</span>
        <select bind:value={language}>
          {#each languages as code (code)}
            <option value={code}>{code.toUpperCase()}</option>
          {/each}
        </select>
      </label>
      <button onclick={() => (theme = theme === 'dark' ? 'light' : 'dark')}>
        {t(theme === 'dark' ? 'settings.theme.light' : 'settings.theme.dark')}
      </button>
      <button onclick={() => (view = view === 'results' ? 'race' : 'results')}>
        {t('results.title')}
      </button>
      {#if me?.state === 'logged_in' && can(role, 'manage_roster')}
        <button onclick={() => (view = view === 'roster' ? 'race' : 'roster')}>
          {t('roster.title')}
        </button>
      {/if}
      {#if me?.state === 'logged_in' && can(role, 'edit_race_profiles')}
        <button onclick={() => (view = view === 'profiles' ? 'race' : 'profiles')}>
          {t('profiles.title')}
        </button>
      {/if}
      {#if me?.state === 'logged_in'}
        <button onclick={() => (view = view === 'account' ? 'race' : 'account')}>
          {me.user.name} · {t(`role.${me.user.role}`)}
        </button>
        <button onclick={logout}>{t('auth.logout')}</button>
      {:else if me?.state === 'logged_out'}
        <button onclick={() => (view = view === 'login' ? 'race' : 'login')}>
          {t('auth.login')}
        </button>
      {/if}
    </div>
  </header>

  {#if !connection.connected}
    <p class="notice">{t('connection.lost')}</p>
  {/if}
  {#if connection.error}
    <p class="notice" role="alert">{t(`error.${connection.error}`)}</p>
  {/if}
  {#if snapshot?.recovery && can(role, 'control_race')}
    {@const recovery = snapshot.recovery}
    <section class="recovery" role="alert">
      <strong>{t('recovery.title')}</strong>
      <p>
        {t('recovery.text', {
          kind: t(`kind.${recovery.kind}`),
          track: recovery.track,
          race: recovery.race_profile,
          when: formatWhen(recovery.started_at, language),
          clock: formatRaceClock(recovery.elapsed_ms),
        })}
      </p>
      <div class="recovery-actions">
        <button onclick={() => connection.send({ type: 'recover_run' })}>
          {t('recovery.continue')}
        </button>
        <button
          onclick={() => {
            if (confirm(t('recovery.confirm_discard'))) connection.send({ type: 'discard_recovery' })
          }}
        >
          {t('recovery.discard')}
        </button>
      </div>
    </section>
  {/if}

  {#if me?.state === 'setup'}
    <AuthForm mode="setup" {api} {t} ondone={loginChanged} />
  {/if}

  {#if view === 'login' && me?.state === 'logged_out'}
    <AuthForm mode="login" {api} {t} ondone={loginChanged} />
  {:else if view === 'account' && me?.state === 'logged_in'}
    <div><button onclick={() => (view = 'race')}>{t('auth.back')}</button></div>
    <AccountPage {api} user={me.user} {t} onloginchange={recheckLogin} />
  {:else if view === 'roster' && me?.state === 'logged_in'}
    <div><button onclick={() => (view = 'race')}>{t('auth.back')}</button></div>
    <RosterPage {api} {t} onloginchange={recheckLogin} />
  {:else if view === 'results'}
    <div class="no-print"><button onclick={() => (view = 'race')}>{t('auth.back')}</button></div>
    <ResultsPage {api} {t} {language} {role} onloginchange={recheckLogin} />
  {:else if view === 'profiles' && me?.state === 'logged_in'}
    <div><button onclick={() => (view = 'race')}>{t('auth.back')}</button></div>
    <ProfilesPage {api} {t} {role} onloginchange={recheckLogin} />
  {:else}
    {#if snapshot?.state === 'setup' && can(role, 'choose_profiles')}
      <section class="setup">
        <label>
          <span>{t('setup.kind')}</span>
          <select
            value={snapshot.kind}
            onchange={(event) =>
              connection.send({ type: 'select_kind', kind: event.currentTarget.value as SessionKind })}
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
            onchange={(event) => connection.send({ type: 'select_track', id: event.currentTarget.value })}
          >
            {#each snapshot.profiles.tracks as profile (profile.id)}
              <option value={profile.id}>{profile.name}</option>
            {/each}
          </select>
        </label>
        <label>
          <span>{t('setup.race')}</span>
          <select
            value={snapshot.race_profile.id}
            onchange={(event) => connection.send({ type: 'select_race', id: event.currentTarget.value })}
          >
            {#each snapshot.profiles.races as profile (profile.id)}
              <option value={profile.id}>{profile.name}</option>
            {/each}
          </select>
        </label>
        <button onclick={() => connection.send({ type: 'reload_profiles' })}>
          {t('action.reload_profiles')}
        </button>
      </section>
    {/if}

    {#if snapshot?.meeting && heats && assigning && roster}
      <MeetingSetup
        meeting={snapshot.meeting}
        drivers={roster.drivers}
        cars={roster.cars}
        send={(message) => connection.send(message)}
        {t}
      />
    {:else if snapshot && assigning && roster}
      <section class="assign">
        <h2>{t('setup.lanes')}</h2>
        {#each snapshot.track.lanes as entry, index (index)}
          <div class="assign-row" style:--lane-color={entry.color}>
            <span class="assign-lane">{laneName(snapshot.track.lanes, index, laneNumber)}</span>
            <label>
              <span class="visually-hidden">{t('setup.driver')}</span>
              <select
                value={entry.driver?.id ?? ''}
                onchange={(event) => assign(index, idOf(event.currentTarget.value), entry.car?.id ?? null)}
              >
                <option value="">{t('setup.no_driver')}</option>
                {#each roster.drivers as driver (driver.id)}
                  <option value={driver.id}>{driver.name}</option>
                {/each}
              </select>
            </label>
            <label>
              <span class="visually-hidden">{t('setup.car')}</span>
              <select
                value={entry.car?.id ?? ''}
                onchange={(event) => assign(index, entry.driver?.id ?? null, idOf(event.currentTarget.value))}
              >
                <option value="">{t('setup.no_car')}</option>
                {#each roster.cars as car (car.id)}
                  <option value={car.id}>{car.name}</option>
                {/each}
              </select>
            </label>
          </div>
        {/each}
        {#if roster.drivers.length === 0}
          <p class="hint">{t('setup.no_drivers_yet')}</p>
        {/if}
      </section>
    {/if}

    {#if snapshot}
      {@const run = runLabel(snapshot)}
      {#if run}
        <p class="run">{run}</p>
      {/if}
      <table>
        <thead>
          <tr>
            <th>{t('column.position')}</th>
            <th>{t('column.lane')}</th>
            <th class="number">{t('column.laps')}</th>
            <th class="number">{t('column.last')}</th>
            <th class="number">{t('column.best')}</th>
            <th class="number">{t('column.gap')}</th>
            {#if withFuel}<th class="fuel">{t('column.fuel')}</th>{/if}
          </tr>
        </thead>
        <tbody>
          {#each snapshot.standings as standing, index (standing.lane)}
            {@const entry = snapshot.track.lanes[standing.lane]}
            <tr style:--lane-color={entry?.color}>
              <td class="position">{index + 1}</td>
              <td class="lane">
                <div class="who">
                  {#if entry?.driver?.photo}
                    <img class="avatar" src={entry.driver.photo} alt="" />
                  {:else if entry?.driver}
                    <span class="avatar">{entry.driver.short_name}</span>
                  {/if}
                  <div>
                    {lane(standing.lane)}
                    {#if standing.finished}<span class="finished">{t('standing.finished')}</span>{/if}
                    {#if entry?.car}<div class="car">{entry.car.name}</div>{/if}
                  </div>
                </div>
              </td>
              <td class="number laps">{standing.laps}</td>
              <td class="number">{formatLapTime(standing.last_lap_ms)}</td>
              <td class="number">{formatLapTime(standing.best_lap_ms)}</td>
              <td class="number">
                {gapLabel(standing.gap, t)}
                {#if standing.penalty_ms > 0}
                  <div class="penalty">
                    {t('standing.penalty', { time: formatLapTime(standing.penalty_ms) })}
                  </div>
                {/if}
              </td>
              {#if withFuel}
                <td class="fuel">
                  {#if standing.fuel}<FuelBar fuel={standing.fuel} {t} />{/if}
                </td>
              {/if}
            </tr>
          {/each}
        </tbody>
      </table>

      {#if can(role, 'control_race')}
        <nav class="controls">
          {#each commandsFor(snapshot.kind, snapshot.state, heats) as command (command)}
            <button class="command command-{command}" onclick={() => give(command)}>
              {t(commandLabel(command, snapshot.state, heats))}
            </button>
          {/each}
        </nav>
      {/if}

      {#if snapshot.meeting && heats}
        <MeetingPanel
          meeting={snapshot.meeting}
          state={snapshot.state}
          lanes={snapshot.track.lanes}
          {t}
        />
      {/if}

      {#if can(role, 'simulate')}
        <p class="hint">{t('hint.simulator', { lanes: laneCount })}</p>
      {/if}
    {/if}
  {/if}

  <ol class="notices" aria-live="polite">
    {#each notices as notice (notice.id)}
      <li>{notice.text}</li>
    {/each}
  </ol>
</main>

<style>
  main {
    max-width: 1100px;
    margin: 0 auto;
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 24px;
  }

  header {
    display: flex;
    align-items: center;
    gap: 20px;
    flex-wrap: wrap;
  }

  .brand {
    font-size: 28px;
    font-weight: 800;
  }

  .brand span {
    color: var(--accent);
  }

  .mode {
    color: var(--muted);
    font-size: 18px;
  }

  .status {
    padding: 6px 14px;
    border-radius: 999px;
    font-weight: 600;
    background: var(--surface);
  }

  .status-running {
    background: var(--running-bg);
    color: var(--running-fg);
  }

  .status-paused {
    background: var(--paused-bg);
    color: var(--paused-fg);
  }

  .run {
    margin: 0;
    font-size: 18px;
    font-weight: 600;
  }

  .notices {
    position: fixed;
    right: 24px;
    bottom: 24px;
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 8px;
    align-items: end;
    pointer-events: none;
  }

  .notices li {
    padding: 10px 16px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-left: 4px solid var(--accent);
    font-size: 18px;
    font-weight: 600;
  }

  .clock {
    font-size: 40px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .settings {
    margin-left: auto;
    display: flex;
    gap: 8px;
  }

  .setup {
    display: flex;
    align-items: end;
    gap: 16px;
    flex-wrap: wrap;
  }

  .setup label {
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--muted);
    font-size: 15px;
    font-weight: 600;
  }

  .setup select {
    min-width: 220px;
    font-size: 18px;
  }

  .assign {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .assign h2 {
    margin: 0;
    font-size: 15px;
    color: var(--muted);
  }

  .assign-row {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
    padding-left: 12px;
    border-left: 8px solid var(--lane-color);
  }

  .assign-lane {
    min-width: 90px;
    font-weight: 600;
  }

  .assign select {
    min-width: 200px;
  }

  .who {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .avatar {
    width: 48px;
    height: 48px;
    flex: none;
    border-radius: 50%;
    object-fit: cover;
    display: grid;
    place-items: center;
    font-size: 14px;
    font-weight: 700;
    background: var(--bg);
    border: 1px solid var(--border);
  }

  .car {
    font-size: 15px;
    color: var(--muted);
  }

  .notice {
    margin: 0;
    padding: 12px 16px;
    border-radius: 12px;
    background: var(--paused-bg);
    color: var(--paused-fg);
  }

  table {
    width: 100%;
    border-collapse: separate;
    border-spacing: 0 8px;
    font-size: 24px;
  }

  th {
    text-align: left;
    color: var(--muted);
    font-size: 15px;
    font-weight: 600;
    padding: 0 16px;
  }

  td {
    background: var(--surface);
    padding: 16px;
  }

  td:first-child {
    border-left: 10px solid var(--lane-color);
    border-radius: 12px 0 0 12px;
  }

  td:last-child {
    border-radius: 0 12px 12px 0;
  }

  .penalty {
    color: var(--highlight);
    font-size: 0.8em;
  }

  td.fuel,
  th.fuel {
    min-width: 10em;
  }

  .number {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .position,
  .laps {
    font-weight: 800;
  }

  .finished {
    margin-left: 12px;
    font-size: 15px;
    color: var(--running-fg);
    background: var(--running-bg);
    padding: 4px 10px;
    border-radius: 999px;
  }

  .controls {
    display: flex;
    gap: 12px;
    flex-wrap: wrap;
  }

  .command {
    font-size: 20px;
    font-weight: 700;
    padding: 16px 28px;
    border-radius: 14px;
  }

  .command-start,
  .command-resume {
    background: var(--accent);
    color: var(--accent-fg);
    border-color: var(--accent);
  }

  .hint {
    margin: 0;
    color: var(--muted);
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }

  .recovery {
    padding: 0.75rem 1rem;
    border: 2px solid var(--paused-fg);
    border-radius: 6px;
    background: var(--paused-bg);
    color: var(--paused-fg);
  }

  .recovery p {
    margin: 0.4rem 0;
  }

  .recovery-actions {
    display: flex;
    gap: 0.5rem;
  }
</style>
