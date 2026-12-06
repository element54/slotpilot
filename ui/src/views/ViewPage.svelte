<script lang="ts">
  // A read-only race view for a display: no login, no controls. Theme and
  // language come from the link, else from this browser; neither is saved,
  // so a view does not change the settings of race control. With sound, the
  // view asks for a click first (browsers block audio until then) and then
  // speaks the chosen events of its lanes and of the race.
  import { untrack } from 'svelte'
  import { announcementText } from '../lib/announcements'
  import { Api, type Role } from '../lib/api'
  import { Connection, serviceUrl } from '../lib/connection.svelte'
  import { detectLanguage, translate, type MessageKey, type Params } from '../lib/i18n'
  import { laneLabel, laneSpokenLabel } from '../lib/lanes'
  import { roleOf } from '../lib/permissions'
  import type { Announcement, StartLights } from '../lib/protocol'
  import { audioClip, SpeechQueue, speechUrl, spokenText } from '../lib/speech'
  import { isCountingDown, lightsTone } from '../lib/startLights'
  import { lightsBeep } from '../lib/tones'
  import { initialTheme } from '../lib/theme'
  import { appendLog, isForLanes, startsAnew, type LogEntry } from '../lib/views/events'
  import {
    PHONE_LANES_KEY,
    phoneButtons,
    phoneLanes,
    rememberedLanes,
  } from '../lib/views/phone'
  import { toggleLane, type ViewSettings } from '../lib/views/route'
  import { shownLanes } from '../lib/views/standings'
  import CockpitView from './CockpitView.svelte'
  import PhoneView from './PhoneView.svelte'
  import TowerView from './TowerView.svelte'
  import TvView from './TvView.svelte'
  import StartLightsPanel from '../StartLightsPanel.svelte'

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
  const phone = $derived(settings.design === 'phone')

  // The phone shows the lanes of the link, else those the driver chose on
  // this phone before; with neither, it asks.
  let remembered = $state(localStorage.getItem(PHONE_LANES_KEY))
  let picking = $state(false)
  const phoneChoice = $derived(phoneLanes(settings.lanes, remembered))
  const choosing = $derived(phone && (picking || phoneChoice === null))
  const chosenLanes = $derived(phone ? (phoneChoice?.lanes ?? null) : settings.lanes)
  const lanes = $derived(shownLanes(chosenLanes, snapshot?.track.lanes.length ?? 0))
  /** The lanes ticked in the picker; `null`: all. */
  let picked = $state<number[] | null>([])

  function pickLanes() {
    picked = phoneChoice?.lanes ?? []
    picking = true
  }

  function savePicked() {
    remembered = rememberedLanes(picked)
    localStorage.setItem(PHONE_LANES_KEY, remembered)
    picking = false
  }

  // Race control logged in on the phone may pause and resume; chaos is for
  // everyone.
  let role = $state<Role | null>(null)
  $effect(() => {
    if (!phone) return
    new Api()
      .me()
      .then((me) => (role = roleOf(me)))
      .catch(() => (role = null))
  })
  const buttons = $derived(
    phoneButtons(
      snapshot?.state ?? 'setup',
      role,
      isCountingDown(snapshot?.start_lights ?? null),
    ),
  )

  // Displays fill the screen; the phone scrolls when its lanes do not fit.
  $effect(() => {
    document.body.style.overflow = phone ? 'auto' : 'hidden'
  })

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

  // A beep for each red light and for the start, if this display plays the
  // tones of the start lights.
  let lastLights: StartLights | null = null
  $effect(() => {
    const lights = snapshot?.start_lights ?? null
    const tone = lightsTone(lastLights, lights)
    lastLights = lights
    if (tone !== null && soundOn === true && settings.say.includes('start_lights')) {
      lightsBeep(tone)
    }
  })

  /** The race events of the shown lanes and of the race, newest first. */
  const LOG_LENGTH = 12
  let log = $state<LogEntry[]>([])
  let nextEntry = 0

  connection.onannouncements = (events: Announcement[]) => {
    const at_ms = connection.snapshot?.elapsed_ms ?? 0
    const entries: LogEntry[] = []
    for (const event of events) {
      if (!isForLanes(event, chosenLanes)) continue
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
{:else if choosing}
  {@const laneCount = snapshot.track.lanes.length}
  <form
    class="picker"
    onsubmit={(event) => {
      event.preventDefault()
      savePicked()
    }}
  >
    <h1>{t('phone.pick')}</h1>
    {#each snapshot.track.lanes as info, lane (lane)}
      <label class="pick" style:--lane-color={info.color}>
        <input
          type="checkbox"
          checked={picked === null || picked.includes(lane)}
          onchange={() => (picked = toggleLane(picked, lane, laneCount))}
        />
        <span class="swatch">{lane + 1}</span>
        {laneLabel(snapshot.track.lanes, lane, (number) => t('lane.name', { number }))}
      </label>
    {/each}
    <label class="pick">
      <input
        type="checkbox"
        checked={picked === null}
        onchange={(event) => (picked = event.currentTarget.checked ? null : [])}
      />
      {t('phone.all_lanes')}
    </label>
    <p class="hint">{t('phone.pick_hint')}</p>
    <button class="primary" disabled={picked !== null && picked.length === 0}>
      {t('phone.show')}
    </button>
  </form>
{:else if lanes.length === 0}
  <p class="message">{t('view.no_lanes')}</p>
{:else if phone}
  <PhoneView
    {snapshot}
    {lanes}
    {t}
    {buttons}
    onchaos={() => connection.send({ type: 'chaos' })}
    ontoggle={() => {
      if (buttons.toggle) connection.send({ type: buttons.toggle })
    }}
    onchangelanes={phoneChoice?.fixed ? null : pickLanes}
  />
{:else if settings.design === 'tv'}
  <TvView {snapshot} {lanes} {log} {t} />
{:else if settings.design === 'cockpit'}
  <CockpitView {snapshot} {lanes} {t} />
{:else}
  <TowerView {snapshot} {lanes} {log} {t} />
{/if}

{#if snapshot?.start_lights && !choosing && lanes.length > 0}
  {@const big = settings.design === 'tv' && !snapshot.start_lights.yellow}
  <div class="start-lights" class:big>
    <StartLightsPanel lights={snapshot.start_lights} {t} size={big ? 'large' : 'compact'} />
  </div>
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
  .start-lights {
    position: fixed;
    top: 12px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 5;
    pointer-events: none;
  }

  .start-lights.big {
    inset: 0;
    transform: none;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--bg) 55%, transparent);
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

  .picker {
    box-sizing: border-box;
    max-width: 480px;
    margin: 0 auto;
    padding: 24px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    font-family: var(--font-view);
  }

  .picker h1 {
    margin: 0 0 8px;
    font-size: 24px;
  }

  .pick {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 14px 16px;
    border-radius: 12px;
    background: var(--surface);
    font-size: 18px;
    font-weight: 600;
  }

  .pick input {
    width: 22px;
    height: 22px;
  }

  .swatch {
    display: inline-grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 8px;
    background: var(--lane-color);
    color: var(--on-lane);
    font-weight: 800;
  }

  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 14px;
  }

  .picker .primary {
    height: 52px;
    font-size: 17px;
    font-weight: 700;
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
