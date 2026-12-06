<script lang="ts">
  // A read-only race view for a display: no login, no controls. Theme and
  // language come from the link, else from this browser; neither is saved,
  // so a view does not change the settings of race control. With sound, the
  // view asks for a click first (browsers block audio until then) and then
  // speaks the chosen events of its lanes and of the race.
  import { untrack } from 'svelte'
  import { announcementText } from '../lib/announcements'
  import { Connection, serviceUrl } from '../lib/connection.svelte'
  import { detectLanguage, translate, type MessageKey, type Params } from '../lib/i18n'
  import { laneLabel, laneSpokenLabel } from '../lib/lanes'
  import type { Announcement } from '../lib/protocol'
  import { audioClip, SpeechQueue, speechUrl, spokenText } from '../lib/speech'
  import { initialTheme } from '../lib/theme'
  import { appendLog, isForLanes, startsAnew, type LogEntry } from '../lib/views/events'
  import type { ViewSettings } from '../lib/views/route'
  import { shownLanes } from '../lib/views/standings'
  import TowerView from './TowerView.svelte'
  import TvView from './TvView.svelte'

  let { settings }: { settings: ViewSettings } = $props()

  const language = $derived(
    settings.language ?? detectLanguage(localStorage.getItem('language'), navigator.languages),
  )
  const theme = $derived(
    settings.theme ??
      initialTheme(
        localStorage.getItem('theme'),
        window.matchMedia('(prefers-color-scheme: dark)').matches,
      ),
  )
  $effect(() => {
    document.documentElement.lang = language
    document.documentElement.dataset.theme = theme
  })

  const t = (key: MessageKey, params?: Params) => translate(language, key, params)

  const connection = new Connection(serviceUrl(window.location))
  const snapshot = $derived(connection.snapshot)
  const lanes = $derived(shownLanes(settings.lanes, snapshot?.track.lanes.length ?? 0))

  /** What the view calls a lane: its driver, else the lane's name. */
  const name = (lane: number) =>
    laneLabel(snapshot?.track.lanes ?? [], lane, (number) => t('lane.name', { number }))

  /** How announcements say a lane: its driver's spoken name, else as shown. */
  const spokenName = (lane: number) =>
    laneSpokenLabel(snapshot?.track.lanes ?? [], lane, (number) => t('lane.name', { number }))

  /** Whether announcements are spoken; `null`: not asked yet. */
  let soundOn = $state<boolean | null>(untrack(() => (settings.sound ? null : false)))
  const speech = new SpeechQueue(audioClip)

  function setSound(on: boolean) {
    soundOn = on
    if (!on) speech.clear()
  }

  function speak(event: Announcement) {
    if (soundOn !== true || !settings.say.includes(event.kind)) return
    const text = spokenText(event, spokenName, t, language, snapshot?.kind)
    if (text !== null) speech.push(speechUrl(language, settings.voice, text))
  }

  /** The race events of the shown lanes and of the race, newest first. */
  const LOG_LENGTH = 12
  let log = $state<LogEntry[]>([])
  let nextEntry = 0

  connection.onannouncements = (events: Announcement[]) => {
    const at_ms = connection.snapshot?.elapsed_ms ?? 0
    const entries: LogEntry[] = []
    for (const event of events) {
      if (!isForLanes(event, settings.lanes)) continue
      if (startsAnew(event)) {
        log = []
        entries.length = 0
        speech.clear()
      }
      speak(event)
      const text = announcementText(event, name, t, undefined, snapshot?.kind)
      if (text !== null) entries.push({ id: nextEntry++, at_ms, text })
    }
    if (entries.length > 0) log = appendLog(log, entries, LOG_LENGTH)
  }
</script>

<svelte:head>
  <title>SlotPilot · {t(`view.design.${settings.design}`)}</title>
</svelte:head>

{#if !snapshot}
  <p class="message">{t('connection.lost')}</p>
{:else if lanes.length === 0}
  <p class="message">{t('view.no_lanes')}</p>
{:else if settings.design === 'tv'}
  <TvView {snapshot} {lanes} {log} {t} />
{:else}
  <TowerView {snapshot} {lanes} {log} {t} />
{/if}

{#if settings.sound && soundOn === null}
  <div class="sound-prompt">
    <div class="card" role="dialog" aria-labelledby="sound-prompt-text">
      <p id="sound-prompt-text">{t('view.sound_prompt')}</p>
      <div class="actions">
        <button class="primary" onclick={() => setSound(true)}>{t('view.sound_enable')}</button>
        <button onclick={() => setSound(false)}>{t('view.sound_skip')}</button>
      </div>
    </div>
  </div>
{:else if settings.sound}
  <button class="sound-toggle" onclick={() => setSound(!soundOn)}>
    {soundOn ? t('view.sound_mute') : t('view.sound_unmute')}
  </button>
{/if}

{#if snapshot && !connection.connected}
  <p class="offline">{t('connection.lost')}</p>
{/if}

<style>
  :global(body) {
    overflow: hidden;
  }

  .message {
    margin: 0;
    height: 100vh;
    display: grid;
    place-items: center;
    padding: 24px;
    box-sizing: border-box;
    text-align: center;
    font-family: var(--font-view);
    font-size: 28px;
    color: var(--muted);
  }

  .sound-prompt {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    padding: 24px;
    background: color-mix(in srgb, var(--bg) 70%, transparent);
    z-index: 10;
  }

  .sound-prompt .card {
    max-width: 480px;
    padding: 24px 28px;
    border-radius: 16px;
    border: 1px solid var(--border);
    background: var(--surface);
    font-family: var(--font-view);
    font-size: 20px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .sound-prompt p {
    margin: 0;
  }

  .sound-prompt .actions {
    display: flex;
    gap: 12px;
    flex-wrap: wrap;
  }

  .sound-toggle {
    position: fixed;
    right: 12px;
    bottom: 12px;
    opacity: 0.35;
    font-size: 13px;
    z-index: 5;
  }

  .sound-toggle:hover,
  .sound-toggle:focus-visible {
    opacity: 1;
  }

  .offline {
    position: fixed;
    left: 50%;
    top: 16px;
    transform: translateX(-50%);
    margin: 0;
    padding: 10px 18px;
    border-radius: 10px;
    background: var(--paused-bg);
    color: var(--paused-fg);
    font-family: var(--font-view);
    font-weight: 600;
  }
</style>
