<script lang="ts">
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
  import type { ClientMessage, Gap, Mode, RaceStatus } from './lib/protocol'
  import { initialTheme, type Theme } from './lib/theme'

  type Command = Exclude<ClientMessage['type'], 'sim_pass'>

  const connection = new Connection(serviceUrl(window.location))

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
    if (!snapshot || event.ctrlKey || event.metaKey || event.altKey) return
    const digit = Number(event.key)
    if (Number.isInteger(digit) && digit >= 1 && digit <= snapshot.lanes) {
      connection.send({ type: 'sim_pass', lane: digit - 1 })
    } else if (event.key === ' ') {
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
      <div class="mode">{modeLabel(snapshot.mode)}</div>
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
    </div>
  </header>

  {#if !connection.connected}
    <p class="notice">{t('connection.lost')}</p>
  {/if}
  {#if connection.error}
    <p class="notice" role="alert">{t(`error.${connection.error}`)}</p>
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
          <tr style="--lane-color: var(--lane-{standing.lane})">
            <td class="position">{index + 1}</td>
            <td class="lane">
              {t('lane.name', { number: standing.lane + 1 })}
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

    <nav class="controls">
      {#each commands[snapshot.state] as command (command)}
        <button class="command command-{command}" onclick={() => run(command)}>
          {t(`action.${command}`)}
        </button>
      {/each}
    </nav>

    <p class="hint">{t('hint.simulator', { lanes: snapshot.lanes })}</p>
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
