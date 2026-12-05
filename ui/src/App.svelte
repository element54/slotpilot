<script lang="ts">
  import AccountPage from './AccountPage.svelte'
  import AuthForm from './AuthForm.svelte'
  import { Api, type Me } from './lib/api'
  import { Connection, serviceUrl } from './lib/connection.svelte'
  import { formatLapTime, formatRaceClock } from './lib/format'
  import {
    detectLanguage,
    languages,
    translate,
    type Language,
    type MessageKey,
    type Params,
  } from './lib/i18n'
  import { laneName } from './lib/lanes'
  import { can, roleOf } from './lib/permissions'
  import type { Gap, Mode, RaceCommand as Command, RaceStatus } from './lib/protocol'
  import { initialTheme, type Theme } from './lib/theme'

  const connection = new Connection(serviceUrl(window.location))
  const api = new Api()

  /** The login of this browser; `null` until the service answered. */
  let me = $state<Me | null>(null)
  /** What the page shows: the race, the login form, or the account page. */
  let view = $state<'race' | 'login' | 'account'>('race')
  const role = $derived(roleOf(me))

  async function refreshLogin() {
    try {
      me = await api.me()
    } catch {
      // The service is unreachable: keep the last state; the live
      // connection shows that it is lost.
    }
    if (me?.state !== 'logged_in' && view === 'account') view = 'race'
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

  function lane(index: number): string {
    return laneName(snapshot?.track.lanes ?? [], index, (number) => t('lane.name', { number }))
  }

  /** The commands race control can give in each state, in button order. */
  const commands: Record<RaceStatus, Command[]> = {
    setup: ['start'],
    running: ['pause', 'end', 'restart', 'discard'],
    paused: ['resume', 'end', 'restart', 'discard'],
    over: ['restart', 'discard'],
  }

  /** Commands that lose the current standings or close the race. */
  const confirmations: Partial<Record<Command, MessageKey>> = {
    end: 'confirm.end',
    discard: 'confirm.discard',
    restart: 'confirm.restart',
  }

  function run(command: Command) {
    const question = confirmations[command]
    if (question && !window.confirm(t(question))) return
    connection.send({ type: command })
  }

  function modeLabel(mode: Mode): string {
    return mode.kind === 'laps'
      ? t('mode.laps', { count: mode.laps })
      : t('mode.time', { minutes: Math.round(mode.duration_ms / 60_000) })
  }

  function gapLabel(gap: Gap | null): string {
    if (gap === null) return ''
    return gap.kind === 'laps' ? t('gap.laps', { count: gap.laps }) : `+${formatLapTime(gap.ms)}`
  }

  function onkeydown(event: KeyboardEvent) {
    if (!snapshot || view !== 'race' || event.ctrlKey || event.metaKey || event.altKey) return
    if (event.target instanceof HTMLInputElement) return
    const digit = Number(event.key)
    if (Number.isInteger(digit) && digit >= 1 && digit <= laneCount) {
      if (can(role, 'simulate')) connection.send({ type: 'sim_pass', lane: digit - 1 })
    } else if (event.key === ' ' && can(role, 'control_race')) {
      event.preventDefault()
      if (snapshot.state === 'running') connection.send({ type: 'pause' })
      if (snapshot.state === 'paused') connection.send({ type: 'resume' })
    }
  }
</script>

<svelte:window {onkeydown} />

<main>
  <header>
    <div class="brand">Slot<span>Pilot</span></div>
    {#if snapshot}
      <div class="mode">{snapshot.track.name} · {modeLabel(snapshot.mode)}</div>
      <div class="status status-{snapshot.state}">{t(`status.${snapshot.state}`)}</div>
      <div class="clock">{formatRaceClock(snapshot.elapsed_ms)}</div>
    {/if}
    <div class="settings">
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

  {#if me?.state === 'setup'}
    <AuthForm mode="setup" {api} {t} ondone={loginChanged} />
  {/if}

  {#if view === 'login' && me?.state === 'logged_out'}
    <AuthForm mode="login" {api} {t} ondone={loginChanged} />
  {:else if view === 'account' && me?.state === 'logged_in'}
    <div><button onclick={() => (view = 'race')}>{t('auth.back')}</button></div>
    <AccountPage {api} user={me.user} {t} onloginchange={recheckLogin} />
  {:else}
    {#if snapshot?.state === 'setup' && can(role, 'choose_profiles')}
      <section class="setup">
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

    {#if snapshot}
      <table>
        <thead>
          <tr>
            <th>{t('column.position')}</th>
            <th>{t('column.lane')}</th>
            <th class="number">{t('column.laps')}</th>
            <th class="number">{t('column.last')}</th>
            <th class="number">{t('column.best')}</th>
            <th class="number">{t('column.gap')}</th>
          </tr>
        </thead>
        <tbody>
          {#each snapshot.standings as standing, index (standing.lane)}
            <tr style:--lane-color={snapshot.track.lanes[standing.lane]?.color}>
              <td class="position">{index + 1}</td>
              <td class="lane">
                {lane(standing.lane)}
                {#if standing.finished}<span class="finished">{t('standing.finished')}</span>{/if}
              </td>
              <td class="number laps">{standing.laps}</td>
              <td class="number">{formatLapTime(standing.last_lap_ms)}</td>
              <td class="number">{formatLapTime(standing.best_lap_ms)}</td>
              <td class="number">{gapLabel(standing.gap)}</td>
            </tr>
          {/each}
        </tbody>
      </table>

      {#if can(role, 'control_race')}
        <nav class="controls">
          {#each commands[snapshot.state] as command (command)}
            <button class="command command-{command}" onclick={() => run(command)}>
              {t(`action.${command}`)}
            </button>
          {/each}
        </nav>
      {/if}

      {#if can(role, 'simulate')}
        <p class="hint">{t('hint.simulator', { lanes: laneCount })}</p>
      {/if}
    {/if}
  {/if}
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
</style>
