<script lang="ts">
  import ClashList from './ClashList.svelte'
  import ScaleInput from './ScaleInput.svelte'
  import { ApiError, apiErrorText, type Api } from './lib/api'
  import type { MessageKey, Params } from './lib/i18n'
  import {
    allChoices,
    downloadText,
    planProfileImport,
    type ClashChoice,
    type ProfileImport,
  } from './lib/transfer'
  import {
    MAX_BOX_NUMBER,
    MAX_LANES,
    REFUEL_KINDS,
    addChaosButton,
    addLane,
    newRaceForm,
    newTrackForm,
    pinLimits,
    raceFileFrom,
    raceFormFrom,
    raceProblems,
    removeChaosButton,
    removeLane,
    trackFileFrom,
    trackFormFrom,
    trackProblems,
    type ChaosForm,
    type PinForm,
    type Problem,
    type Profile,
    type RaceFile,
    type RaceForm,
    type TrackFile,
    type TrackForm,
  } from './lib/profiles'

  interface Props {
    api: Api
    t: (key: MessageKey, params?: Params) => string
    /** Which profiles the page edits: track profiles (admins only) or
     * race profiles. */
    kind: 'tracks' | 'races'
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void
  }

  let { api, t, kind, onloginchange }: Props = $props()

  let tracks = $state<Profile<TrackFile>[]>([])
  let races = $state<Profile<RaceFile>[]>([])
  let error = $state<string | null>(null)

  /** The track profile being edited (`null`: a new one) and the form. */
  let editingTrack = $state<string | null>(null)
  let track = $state<TrackForm>(newTrackForm())
  /** Whether saving was tried, so the form shows its problems. */
  let trackTried = $state(false)
  const trackIssues = $derived(trackProblems(track))
  const limits = $derived(pinLimits(track.controller))

  let editingRace = $state<string | null>(null)
  let race = $state<RaceForm>(newRaceForm())
  let raceTried = $state(false)
  const raceIssues = $derived(raceProblems(race))

  function failed(reason: unknown): string {
    if (reason instanceof ApiError && reason.code === 'unauthorized') onloginchange()
    return apiErrorText(reason, t)
  }

  /** Runs a change, then shows the lists as the service has them. */
  async function change(work: () => Promise<unknown>): Promise<boolean> {
    error = null
    let ok = true
    try {
      await work()
    } catch (reason) {
      error = failed(reason)
      ok = false
    }
    try {
      ;[tracks, races] = await Promise.all([api.tracks(), api.races()])
    } catch (reason) {
      error ??= failed(reason)
    }
    return ok
  }

  void change(async () => {})

  /** A number input's value; `null` while empty or not a number. */
  function numberOf(input: HTMLInputElement): number | null {
    return Number.isNaN(input.valueAsNumber) ? null : input.valueAsNumber
  }

  function problemText(problem: Problem): string {
    return t(problem.key, problem.params)
  }

  function editTrack(existing: Profile<TrackFile>, copy = false) {
    editingTrack = copy ? null : existing.id
    track = trackFormFrom(existing.profile)
    if (copy) track.name = t('profiles.copy_name', { name: existing.profile.name })
    trackTried = false
  }

  function resetTrack() {
    editingTrack = null
    track = newTrackForm()
    trackTried = false
  }

  async function saveTrack(event: SubmitEvent) {
    event.preventDefault()
    trackTried = true
    if (trackIssues.length > 0) return
    const file = trackFileFrom(track)
    const id = editingTrack
    const saved = await change(() =>
      id === null ? api.createTrack(file) : api.updateTrack(id, file),
    )
    if (saved) resetTrack()
  }

  function deleteTrack(existing: Profile<TrackFile>) {
    if (!window.confirm(t('profiles.confirm_delete', { name: existing.profile.name }))) return
    void change(() => api.deleteTrack(existing.id)).then(() => {
      if (editingTrack === existing.id) resetTrack()
    })
  }

  function editRace(existing: Profile<RaceFile>, copy = false) {
    editingRace = copy ? null : existing.id
    race = raceFormFrom(existing.profile)
    if (copy) race.name = t('profiles.copy_name', { name: existing.profile.name })
    raceTried = false
  }

  function resetRace() {
    editingRace = null
    race = newRaceForm()
    raceTried = false
  }

  async function saveRace(event: SubmitEvent) {
    event.preventDefault()
    raceTried = true
    if (raceIssues.length > 0) return
    const file = raceFileFrom(race)
    const id = editingRace
    const saved = await change(() => (id === null ? api.createRace(file) : api.updateRace(id, file)))
    if (saved) resetRace()
  }

  function deleteRace(existing: Profile<RaceFile>) {
    if (!window.confirm(t('profiles.confirm_delete', { name: existing.profile.name }))) return
    void change(() => api.deleteRace(existing.id)).then(() => {
      if (editingRace === existing.id) resetRace()
    })
  }

  /** Offers a profile as its file, `<id>.json`. */
  function download(existing: Profile<TrackFile> | Profile<RaceFile>) {
    downloadText(`${existing.id}.json`, `${JSON.stringify(existing.profile, null, 2)}\n`)
  }

  /** Profile files read for an import, some clashing with existing ones. */
  let pending = $state<{ plan: ProfileImport; profile: unknown }[] | null>(null)
  let choices = $state<Record<string, ClashChoice>>({})
  let notice = $state<string | null>(null)

  async function chooseImport(input: HTMLInputElement) {
    const files = [...(input.files ?? [])]
    input.value = ''
    if (files.length === 0) return
    error = null
    notice = null
    const format = kind === 'tracks' ? 'slotpilot.track' : 'slotpilot.race'
    const existing = kind === 'tracks' ? tracks : races
    const read: { plan: ProfileImport; profile: unknown }[] = []
    const refused: string[] = []
    for (const file of files) {
      let profile: { format?: unknown; name?: unknown } | null = null
      try {
        profile = JSON.parse(await file.text())
      } catch {
        profile = null
      }
      if (profile?.format !== format || typeof profile.name !== 'string') {
        refused.push(file.name)
        continue
      }
      read.push({ plan: planProfileImport(file.name, { name: profile.name }, existing), profile })
    }
    if (refused.length > 0) {
      error = t('profiles.import_not_profile', { files: refused.join(', ') })
    }
    const clashing = read.filter((entry) => entry.plan.clash !== null)
    if (clashing.length === 0) {
      void runImport(read)
    } else {
      choices = allChoices(
        clashing.map((entry) => ({ key: entry.plan.id })),
        'skip',
      )
      pending = read
    }
  }

  async function runImport(read: { plan: ProfileImport; profile: unknown }[]) {
    pending = null
    if (read.length === 0) return
    let imported = 0
    await change(async () => {
      for (const { plan, profile } of read) {
        if (plan.clash === null) {
          await api.importProfile(kind, plan.id, profile, false)
        } else if (choices[plan.id] === 'replace') {
          await api.importProfile(kind, plan.clash, profile, true)
        } else {
          continue
        }
        imported += 1
      }
    })
    notice = t('profiles.imported', { count: imported })
  }

  function raceSummary(file: RaceFile): string {
    return file.mode.kind === 'laps'
      ? t('mode.laps', { count: file.mode.laps })
      : t('mode.time', { minutes: Math.round((file.mode.duration_s / 60) * 100) / 100 })
  }

  const PENALTY_KINDS = ['time', 'laps', 'stop_and_go', 'disqualified'] as const
</script>

<!-- One input or output of a lane: its number (empty: not wired) and the
     level at which it is active or on. -->
{#snippet pin(form: PinForm, label: string, level: MessageKey, max: number)}
  <fieldset class="pin">
    <legend>{label}</legend>
    <div class="pin-fields">
      <label>
        <span>{t('profiles.pin_number')}</span>
        <input
          type="number"
          min="1"
          {max}
          step="1"
          placeholder={t('profiles.pin_none')}
          value={form.number ?? ''}
          oninput={(e) => (form.number = numberOf(e.currentTarget))}
        />
      </label>
      <label>
        <span>{t(level)}</span>
        <select bind:value={form.level}>
          <option value="low">{t('profiles.level.low')}</option>
          <option value="high">{t('profiles.level.high')}</option>
        </select>
      </label>
    </div>
  </fieldset>
{/snippet}

{#snippet chaosPin(form: ChaosForm, label: string, max: number)}
  <div class="chaos-pin">
    {@render pin(form, label, 'profiles.level.active', max)}
    <label>
      <span>{t('profiles.chaos_kind')}</span>
      <select
        value={form.switch ? 'switch' : 'button'}
        onchange={(e) => (form.switch = e.currentTarget.value === 'switch')}
        title={t('profiles.chaos_kind_hint')}
      >
        <option value="button">{t('profiles.chaos_kind.button')}</option>
        <option value="switch">{t('profiles.chaos_kind.switch')}</option>
      </select>
    </label>
  </div>
{/snippet}

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}
{#if notice}
  <p class="success" role="status">{notice}</p>
{/if}
<p class="muted">{t('profiles.applies_later')}</p>

<div class="transfer">
  <label class="button">
    {t('profiles.import')}
    <input
      type="file"
      accept="application/json,.json"
      multiple
      hidden
      onchange={(event) => chooseImport(event.currentTarget)}
    />
  </label>
</div>

{#if pending}
  {@const waiting = pending}
  <ClashList
    items={waiting
      .filter((entry) => entry.plan.clash !== null)
      .map((entry) => ({
        key: entry.plan.id,
        label: entry.plan.name,
        detail: t('profiles.clash_detail', { id: entry.plan.clash ?? '' }),
      }))}
    bind:choices
    {t}
    onconfirm={() => runImport(waiting)}
    oncancel={() => (pending = null)}
  />
{/if}

<section class="profiles">
  {#if kind === 'tracks'}
    <div class="panel">
      <h2>{t('profiles.tracks')}</h2>
      {#if tracks.length === 0}
        <p class="muted">{t('profiles.none')}</p>
      {:else}
        <ul class="list">
          {#each tracks as existing (existing.id)}
            <li>
              <span class="swatches" aria-hidden="true">
                {#each existing.profile.lanes as lane, index (index)}
                  <span class="swatch" style:--lane-color={lane.color}></span>
                {/each}
              </span>
              <div class="who">
                <strong>{existing.profile.name}</strong>
                <span class="muted">
                  {existing.id}.json · {t('profiles.lanes_count', {
                    count: existing.profile.lanes.length,
                  })}
                </span>
              </div>
              <div class="actions">
                <button onclick={() => download(existing)}>{t('profiles.download')}</button>
                <button onclick={() => editTrack(existing)}>{t('profiles.edit')}</button>
                <button onclick={() => editTrack(existing, true)}>{t('profiles.copy')}</button>
                <button onclick={() => deleteTrack(existing)}>{t('profiles.delete')}</button>
              </div>
            </li>
          {/each}
        </ul>
      {/if}

      <form class="form" onsubmit={saveTrack} novalidate>
        <h3>{editingTrack === null ? t('profiles.new_track') : t('profiles.edit_track')}</h3>
        <label>
          <span>{t('profiles.name')}</span>
          <input bind:value={track.name} autocomplete="off" />
        </label>
        <label>
          <span>{t('profiles.grid')}</span>
          <select bind:value={track.grid}>
            <option value="past_line">{t('profiles.grid.past_line')}</option>
            <option value="before_line">{t('profiles.grid.before_line')}</option>
          </select>
        </label>
        <label>
          <span>{t('profiles.controller')}</span>
          <select bind:value={track.controller}>
            <option value="simulator">{t('profiles.controller.simulator')}</option>
            <option value="legacy_arduino_due">{t('profiles.controller.legacy_arduino_due')}</option>
            <option value="legacy_usb_box">{t('profiles.controller.legacy_usb_box')}</option>
          </select>
        </label>
        {#if track.controller === 'legacy_arduino_due'}
          <label>
            <span>{t('profiles.port')}</span>
            <input bind:value={track.port} placeholder={t('profiles.port_hint')} autocomplete="off" />
          </label>
        {:else if track.controller === 'legacy_usb_box'}
          <label class="narrow">
            <span>{t('profiles.box_number')}</span>
            <input
              type="number"
              min="1"
              max={MAX_BOX_NUMBER}
              step="1"
              placeholder={t('profiles.box_number_auto')}
              value={track.boxNumber ?? ''}
              oninput={(e) => (track.boxNumber = numberOf(e.currentTarget))}
            />
          </label>
          <p class="hint">{t('profiles.box_number_hint')}</p>
        {/if}
        <fieldset>
          <legend>{t('profiles.lanes')}</legend>
          {#each track.lanes as lane, index (index)}
            <div class="lane">
              <strong>{t('profiles.lane', { number: index + 1 })}</strong>
              <label>
                <span>{t('profiles.lane_name')}</span>
                <input
                  bind:value={lane.name}
                  placeholder={t('profiles.lane_name_hint', { number: index + 1 })}
                  autocomplete="off"
                />
              </label>
              <label class="narrow">
                <span>{t('profiles.lane_color')}</span>
                <input type="color" bind:value={lane.color} />
              </label>
              <label class="narrow">
                <span>{t('profiles.min_lap_s')}</span>
                <input
                  type="number"
                  min="0.001"
                  step="any"
                  value={lane.minLapS ?? ''}
                  oninput={(e) => (lane.minLapS = numberOf(e.currentTarget))}
                />
              </label>
              <label class="narrow">
                <span>{t('profiles.length_cm')}</span>
                <input
                  type="number"
                  min="1"
                  step="1"
                  value={lane.lengthCm ?? ''}
                  placeholder={t('profiles.length_cm_hint')}
                  oninput={(e) => (lane.lengthCm = numberOf(e.currentTarget))}
                />
              </label>
              <label>
                <span>{t('profiles.refuel')}</span>
                <select bind:value={lane.refuel}>
                  {#each REFUEL_KINDS as kind (kind)}
                    <option value={kind}>{t(`profiles.refuel.${kind}`)}</option>
                  {/each}
                </select>
              </label>
              <button
                type="button"
                disabled={track.lanes.length <= 1}
                onclick={() => (track = removeLane(track, index))}
              >
                {t('profiles.remove_lane')}
              </button>
              {#if track.controller !== 'simulator'}
                <div class="wiring">
                  {@render pin(lane.sensor, t('profiles.sensor'), 'profiles.level.active', limits.input)}
                  {@render pin(lane.power, t('profiles.power'), 'profiles.level.on', limits.output)}
                  {@render chaosPin(lane.chaos, t('profiles.chaos'), limits.input)}
                  {#if lane.refuel === 'sensor'}
                    {@render pin(lane.refuelSensor, t('profiles.refuel_sensor'), 'profiles.level.active', limits.input)}
                  {:else if lane.refuel === 'zone'}
                    {@render pin(lane.refuelEntry, t('profiles.refuel_entry'), 'profiles.level.active', limits.input)}
                    {@render pin(lane.refuelExit, t('profiles.refuel_exit'), 'profiles.level.active', limits.input)}
                  {/if}
                </div>
              {/if}
            </div>
          {/each}
          <div>
            <button
              type="button"
              disabled={track.lanes.length >= MAX_LANES}
              onclick={() => (track = addLane(track))}
            >
              {t('profiles.add_lane')}
            </button>
          </div>
        </fieldset>
        {#if track.controller !== 'simulator'}
          <fieldset>
            <legend>{t('profiles.chaos_buttons')}</legend>
            <p class="hint">{t('profiles.chaos_buttons_hint')}</p>
            {#each track.chaosButtons as button, index (index)}
              <div class="chaos-button">
                {@render chaosPin(button, t('profiles.chaos_button', { number: index + 1 }), limits.input)}
                <button type="button" onclick={() => (track = removeChaosButton(track, index))}>
                  {t('profiles.remove_chaos_button')}
                </button>
              </div>
            {/each}
            <div>
              <button type="button" onclick={() => (track = addChaosButton(track))}>
                {t('profiles.add_chaos_button')}
              </button>
            </div>
          </fieldset>
          <fieldset>
            <legend>{t('profiles.track_lights')}</legend>
            <p class="hint">{t('profiles.track_lights_hint')}</p>
            <div class="wiring">
              {#each track.startLights.red as red, index (index)}
                {@render pin(
                  red,
                  t('profiles.light_red', { number: index + 1 }),
                  'profiles.level.on',
                  limits.output,
                )}
              {/each}
              {@render pin(track.startLights.green, t('profiles.light_green'), 'profiles.level.on', limits.output)}
              {@render pin(track.startLights.yellow, t('profiles.light_yellow'), 'profiles.level.on', limits.output)}
            </div>
            <label class="check">
              <input type="checkbox" bind:checked={track.startLights.yellowBlinks} />
              <span>{t('profiles.light_yellow_blinks')}</span>
            </label>
          </fieldset>
        {/if}
        {#if trackTried && trackIssues.length > 0}
          <ul class="problems" role="alert">
            {#each trackIssues as problem, index (index)}
              <li>{problemText(problem)}</li>
            {/each}
          </ul>
        {/if}
        <div class="buttons">
          <button class="primary" type="submit">{t('action.save')}</button>
          {#if editingTrack !== null || track.name}
            <button type="button" onclick={resetTrack}>{t('action.cancel')}</button>
          {/if}
        </div>
      </form>
    </div>
  {:else}
    <div class="panel">
      <h2>{t('profiles.races')}</h2>
      {#if races.length === 0}
        <p class="muted">{t('profiles.none')}</p>
      {:else}
        <ul class="list">
          {#each races as existing (existing.id)}
            <li>
              <div class="who">
                <strong>{existing.profile.name}</strong>
                <span class="muted">{existing.id}.json · {raceSummary(existing.profile)}</span>
              </div>
              <div class="actions">
                <button onclick={() => download(existing)}>{t('profiles.download')}</button>
                <button onclick={() => editRace(existing)}>{t('profiles.edit')}</button>
                <button onclick={() => editRace(existing, true)}>{t('profiles.copy')}</button>
                <button onclick={() => deleteRace(existing)}>{t('profiles.delete')}</button>
              </div>
            </li>
          {/each}
        </ul>
      {/if}

      <form class="form" onsubmit={saveRace} novalidate>
        <h3>{editingRace === null ? t('profiles.new_race') : t('profiles.edit_race')}</h3>
        <label>
          <span>{t('profiles.name')}</span>
          <input bind:value={race.name} autocomplete="off" />
        </label>

        <fieldset>
          <legend>{t('kind.race')}</legend>
          <div class="pair">
            <label>
              <span>{t('profiles.mode')}</span>
              <select bind:value={race.mode}>
                <option value="laps">{t('profiles.mode.laps')}</option>
                <option value="time">{t('profiles.mode.time')}</option>
              </select>
            </label>
            {#if race.mode === 'laps'}
              <label>
                <span>{t('profiles.laps')}</span>
                <input
                  type="number"
                  min="1"
                  step="1"
                  value={race.laps ?? ''}
                  oninput={(e) => (race.laps = numberOf(e.currentTarget))}
                />
              </label>
            {:else}
              <label>
                <span>{t('profiles.duration_min')}</span>
                <input
                  type="number"
                  min="0"
                  step="any"
                  value={race.durationMin ?? ''}
                  oninput={(e) => (race.durationMin = numberOf(e.currentTarget))}
                />
              </label>
            {/if}
          </div>
          <label>
            <span>{t('profiles.finish')}</span>
            <select bind:value={race.finish}>
              <option value="each_driver">{t('profiles.finish.each_driver')}</option>
              <option value="after_leader">{t('profiles.finish.after_leader')}</option>
            </select>
          </label>
          <label>
            <span>{t('profiles.scale')}</span>
            <ScaleInput id="race-scale" bind:value={race.scale} placeholder={t('profiles.scale_hint')} />
          </label>
        </fieldset>

        <fieldset>
          <legend>{t('profiles.pause')}</legend>
          <div class="pair">
            <label>
              <span>{t('profiles.running_lap')}</span>
              <select bind:value={race.runningLap}>
                <option value="continue">{t('profiles.running_lap.continue')}</option>
                <option value="restart">{t('profiles.running_lap.restart')}</option>
              </select>
            </label>
            <label>
              <span>{t('profiles.race_clock')}</span>
              <select bind:value={race.raceClock}>
                <option value="runs">{t('profiles.race_clock.runs')}</option>
                <option value="stops">{t('profiles.race_clock.stops')}</option>
              </select>
            </label>
          </div>
        </fieldset>

        <fieldset>
          <legend>{t('kind.practice')}</legend>
          <label>
            <span>{t('profiles.practice_ranking')}</span>
            <select bind:value={race.practiceRanking}>
              <option value="best_lap">{t('profiles.ranking.best_lap')}</option>
              <option value="laps">{t('profiles.ranking.laps')}</option>
            </select>
          </label>
          <label class="check">
            <input type="checkbox" bind:checked={race.practiceLimited} />
            <span>{t('profiles.practice_limited')}</span>
          </label>
          {#if race.practiceLimited}
            <label>
              <span>{t('profiles.practice_limit_min')}</span>
              <input
                type="number"
                min="0"
                step="any"
                value={race.practiceLimitMin ?? ''}
                oninput={(e) => (race.practiceLimitMin = numberOf(e.currentTarget))}
              />
            </label>
          {/if}
        </fieldset>

        <fieldset>
          <legend>{t('kind.qualifying')}</legend>
          <div class="pair">
            <label>
              <span>{t('profiles.qualifying_length')}</span>
              <select bind:value={race.qualifyingMode}>
                <option value="time">{t('profiles.duration_min')}</option>
                <option value="laps">{t('profiles.laps')}</option>
              </select>
            </label>
            {#if race.qualifyingMode === 'laps'}
              <label>
                <span>{t('profiles.laps')}</span>
                <input
                  type="number"
                  min="1"
                  step="1"
                  value={race.qualifyingLaps ?? ''}
                  oninput={(e) => (race.qualifyingLaps = numberOf(e.currentTarget))}
                />
              </label>
            {:else}
              <label>
                <span>{t('profiles.duration_min')}</span>
                <input
                  type="number"
                  min="0"
                  step="any"
                  value={race.qualifyingDurationMin ?? ''}
                  oninput={(e) => (race.qualifyingDurationMin = numberOf(e.currentTarget))}
                />
              </label>
            {/if}
          </div>
          <div class="pair">
            <label>
              <span>{t('profiles.qualifying_format')}</span>
              <select bind:value={race.qualifyingFormat}>
                <option value="simultaneous">{t('profiles.format.simultaneous')}</option>
                <option value="one_at_a_time">{t('profiles.format.one_at_a_time')}</option>
              </select>
            </label>
            {#if race.qualifyingFormat === 'one_at_a_time'}
              <label>
                <span>{t('profiles.qualifying_lane')}</span>
                <input
                  type="number"
                  min="1"
                  max={MAX_LANES}
                  step="1"
                  value={race.qualifyingLane ?? ''}
                  oninput={(e) => (race.qualifyingLane = numberOf(e.currentTarget))}
                />
              </label>
            {/if}
          </div>
        </fieldset>

        <fieldset>
          <legend>{t('profiles.meeting')}</legend>
          <label>
            <span>{t('profiles.meeting_format')}</span>
            <select bind:value={race.meeting}>
              <option value="none">{t('profiles.meeting.none')}</option>
              <option value="rotation">{t('profiles.meeting.rotation')}</option>
              <option value="heats_and_final">{t('profiles.meeting.heats_and_final')}</option>
            </select>
          </label>
          {#if race.meeting === 'rotation'}
            <label>
              <span>{t('profiles.meeting_rotation')}</span>
              <select bind:value={race.meetingRotation}>
                <option value="sequential">{t('profiles.rotation.sequential')}</option>
                <option value="alternating">{t('profiles.rotation.alternating')}</option>
              </select>
            </label>
          {:else if race.meeting === 'heats_and_final'}
            <div class="pair">
              <label>
                <span>{t('profiles.meeting_seeding')}</span>
                <select bind:value={race.meetingSeeding}>
                  <option value="consecutive">{t('profiles.seeding.consecutive')}</option>
                  <option value="spread">{t('profiles.seeding.spread')}</option>
                </select>
              </label>
              <label>
                <span>{t('profiles.meeting_heat_rotation')}</span>
                <select bind:value={race.meetingHeatRotation}>
                  <option value="none">{t('profiles.rotation.none')}</option>
                  <option value="sequential">{t('profiles.rotation.sequential')}</option>
                  <option value="alternating">{t('profiles.rotation.alternating')}</option>
                </select>
              </label>
            </div>
            <label class="check">
              <input type="checkbox" bind:checked={race.meetingFinalistsLimited} />
              <span>{t('profiles.meeting_finalists_limited')}</span>
            </label>
            <div class="pair">
              {#if race.meetingFinalistsLimited}
                <label>
                  <span>{t('profiles.meeting_finalists')}</span>
                  <input
                    type="number"
                    min="1"
                    max={MAX_LANES}
                    step="1"
                    value={race.meetingFinalists ?? ''}
                    oninput={(e) => (race.meetingFinalists = numberOf(e.currentTarget))}
                  />
                </label>
              {/if}
              <label>
                <span>{t('profiles.meeting_final_rotation')}</span>
                <select bind:value={race.meetingFinalRotation}>
                  <option value="none">{t('profiles.final_rotation.none')}</option>
                  <option value="sequential">{t('profiles.rotation.sequential')}</option>
                  <option value="alternating">{t('profiles.rotation.alternating')}</option>
                </select>
              </label>
            </div>
          {/if}
        </fieldset>

        <fieldset>
          <legend>{t('profiles.fuel')}</legend>
          <label class="check">
            <input type="checkbox" bind:checked={race.fuel} />
            <span>{t('profiles.fuel_on')}</span>
          </label>
          {#if race.fuel}
            <p class="hint">{t('profiles.fuel_hint')}</p>
            <div class="pair">
                <label>
                  <span>{t('profiles.fuel_consumption')}</span>
                  <input
                    type="number"
                    min="0"
                    max="100"
                    step="any"
                    value={race.fuelConsumption ?? ''}
                    oninput={(e) => (race.fuelConsumption = numberOf(e.currentTarget))}
                  />
                </label>
                <label>
                  <span>{t('profiles.fuel_low')}</span>
                  <input
                    type="number"
                    min="0"
                    max="100"
                    step="any"
                    value={race.fuelLow ?? ''}
                    oninput={(e) => (race.fuelLow = numberOf(e.currentTarget))}
                  />
                </label>
            </div>
            <div class="pair">
              <label>
                <span>{t('profiles.fuel_refuel')}</span>
                <select bind:value={race.fuelRefuel}>
                  <option value="rate">{t('profiles.fuel_refuel.rate')}</option>
                  <option value="amount">{t('profiles.fuel_refuel.amount')}</option>
                  <option value="full">{t('profiles.fuel_refuel.full')}</option>
                </select>
              </label>
              {#if race.fuelRefuel === 'rate'}
                <label>
                  <span>{t('profiles.fuel_rate')}</span>
                  <input
                    type="number"
                    min="0"
                    step="any"
                    value={race.fuelRate ?? ''}
                    oninput={(e) => (race.fuelRate = numberOf(e.currentTarget))}
                  />
                </label>
              {:else if race.fuelRefuel === 'amount'}
                <label>
                  <span>{t('profiles.fuel_amount')}</span>
                  <input
                    type="number"
                    min="0"
                    max="100"
                    step="any"
                    value={race.fuelAmount ?? ''}
                    oninput={(e) => (race.fuelAmount = numberOf(e.currentTarget))}
                  />
                </label>
              {/if}
            </div>
            <div class="pair">
                <label>
                  <span>{t('profiles.fuel_delay')}</span>
                  <input
                    type="number"
                    min="0"
                    step="0.1"
                    value={race.fuelDelayS ?? ''}
                    oninput={(e) => (race.fuelDelayS = numberOf(e.currentTarget))}
                  />
                </label>
              <label>
                <span>{t('profiles.fuel_empty')}</span>
                <select bind:value={race.fuelEmpty}>
                  <option value="laps_do_not_count">{t('profiles.fuel_empty.laps_do_not_count')}</option>
                  <option value="penalty">{t('profiles.fuel_empty.penalty')}</option>
                </select>
              </label>
            </div>
            {#if race.fuelEmpty === 'penalty'}
              <div class="pair">
                <label>
                  <span>{t('profiles.fuel_penalty')}</span>
                  <input
                    type="number"
                    min="0"
                    step="any"
                    value={race.fuelPenaltyS ?? ''}
                    oninput={(e) => (race.fuelPenaltyS = numberOf(e.currentTarget))}
                  />
                </label>
              </div>
            {/if}
          {/if}
        </fieldset>

        <fieldset>
          <legend>{t('profiles.lights')}</legend>
          <label class="check">
            <input type="checkbox" bind:checked={race.startLights} />
            <span>{t('profiles.lights_on')}</span>
          </label>
          {#if race.startLights}
            <p class="hint">{t('profiles.lights_hint')}</p>
            <label class="check">
              <input type="checkbox" bind:checked={race.lightsRace} />
              <span>{t('profiles.lights_race')}</span>
            </label>
            <label class="check">
              <input type="checkbox" bind:checked={race.lightsQualifying} />
              <span>{t('profiles.lights_qualifying')}</span>
            </label>
            <label class="check">
              <input type="checkbox" bind:checked={race.lightsResume} />
              <span>{t('profiles.lights_resume')}</span>
            </label>
            <label>
              <span>{t('profiles.lights_false_start')}</span>
              <select bind:value={race.lightsFalseStart}>
                <option value="abort">{t('profiles.lights_false_start.abort')}</option>
                <option value="report">{t('profiles.lights_false_start.report')}</option>
              </select>
            </label>
          {/if}
        </fieldset>

        <fieldset>
          <legend>{t('penalties.title')}</legend>
          <p class="hint">{t('profiles.penalties_hint')}</p>
          <div class="pair">
            <label>
              <span>{t('profiles.penalty_stand')}</span>
              <input
                type="number"
                min="0"
                step="0.1"
                value={race.penaltyStandS ?? ''}
                oninput={(e) => (race.penaltyStandS = numberOf(e.currentTarget))}
              />
            </label>
            <label>
              <span>{t('profiles.penalty_within')}</span>
              <input
                type="number"
                min="0"
                step="1"
                value={race.penaltyWithinLaps ?? ''}
                oninput={(e) => (race.penaltyWithinLaps = numberOf(e.currentTarget))}
              />
            </label>
            <label>
              <span>{t('profiles.penalty_replacement')}</span>
              <input
                type="number"
                min="0"
                step="0.1"
                value={race.penaltyReplacementS ?? ''}
                oninput={(e) => (race.penaltyReplacementS = numberOf(e.currentTarget))}
              />
            </label>
          </div>

          <h4>{t('penalties.catalog')}</h4>
          {#each race.penaltyCatalog as named, index (index)}
            <div class="pair penalty-row">
              <label>
                <span>{t('profiles.penalty_name')}</span>
                <input type="text" maxlength="60" bind:value={named.name} />
              </label>
              <label>
                <span>{t('penalties.kind')}</span>
                <select bind:value={named.kind}>
                  {#each PENALTY_KINDS as kind (kind)}
                    <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
                  {/each}
                </select>
              </label>
              {#if named.kind === 'time' || named.kind === 'laps'}
                <label>
                  <span>{named.kind === 'time' ? t('profiles.penalty_seconds') : t('profiles.penalty_laps')}</span>
                  <input
                    type="number"
                    min="0"
                    step={named.kind === 'time' ? 'any' : '1'}
                    value={named.amount ?? ''}
                    oninput={(e) => (named.amount = numberOf(e.currentTarget))}
                  />
                </label>
              {/if}
              <button
                type="button"
                onclick={() => (race.penaltyCatalog = race.penaltyCatalog.filter((_, i) => i !== index))}
              >
                {t('profiles.penalty_remove')}
              </button>
            </div>
          {/each}
          <div>
            <button
              type="button"
              onclick={() =>
                (race.penaltyCatalog = [
                  ...race.penaltyCatalog,
                  { name: '', kind: 'time', amount: 5 },
                ])}
            >
              {t('profiles.penalty_add')}
            </button>
          </div>

          <h4>{t('profiles.penalty_automatic')}</h4>
          <p class="hint">{t('profiles.penalty_automatic_hint')}</p>
          <div class="pair">
            <label>
              <span>{t('profiles.penalty_false_start')}</span>
              <select bind:value={race.penaltyFalseStart}>
                <option value="none">{t('profiles.penalty_none')}</option>
                {#each PENALTY_KINDS as kind (kind)}
                  <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
                {/each}
              </select>
            </label>
            {#if race.penaltyFalseStart === 'time' || race.penaltyFalseStart === 'laps'}
              <label>
                <span>{race.penaltyFalseStart === 'time' ? t('profiles.penalty_seconds') : t('profiles.penalty_laps')}</span>
                <input
                  type="number"
                  min="0"
                  step={race.penaltyFalseStart === 'time' ? 'any' : '1'}
                  value={race.penaltyFalseStartAmount ?? ''}
                  oninput={(e) => (race.penaltyFalseStartAmount = numberOf(e.currentTarget))}
                />
              </label>
            {/if}
          </div>
          <div class="pair">
            <label>
              <span>{t('profiles.penalty_chaos')}</span>
              <select bind:value={race.penaltyChaos}>
                <option value="none">{t('profiles.penalty_none')}</option>
                {#each PENALTY_KINDS as kind (kind)}
                  <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
                {/each}
              </select>
            </label>
            {#if race.penaltyChaos === 'time' || race.penaltyChaos === 'laps'}
              <label>
                <span>{race.penaltyChaos === 'time' ? t('profiles.penalty_seconds') : t('profiles.penalty_laps')}</span>
                <input
                  type="number"
                  min="0"
                  step={race.penaltyChaos === 'time' ? 'any' : '1'}
                  value={race.penaltyChaosAmount ?? ''}
                  oninput={(e) => (race.penaltyChaosAmount = numberOf(e.currentTarget))}
                />
              </label>
            {/if}
          </div>
        </fieldset>

        {#if raceTried && raceIssues.length > 0}
          <ul class="problems" role="alert">
            {#each raceIssues as problem, index (index)}
              <li>{problemText(problem)}</li>
            {/each}
          </ul>
        {/if}
        <div class="buttons">
          <button class="primary" type="submit">{t('action.save')}</button>
          {#if editingRace !== null || race.name}
            <button type="button" onclick={resetRace}>{t('action.cancel')}</button>
          {/if}
        </div>
      </form>
    </div>
  {/if}
</section>

<style>
  .transfer {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    margin-bottom: 16px;
  }

  .button {
    display: inline-block;
    font: inherit;
    color: var(--fg);
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 8px 14px;
    cursor: pointer;
  }

  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 0.9em;
  }

  .profiles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(380px, 1fr));
    gap: 24px;
    align-items: start;
  }

  .list {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .list li {
    display: flex;
    align-items: center;
    gap: 8px 12px;
    flex-wrap: wrap;
    padding: 10px 0;
    border-bottom: 1px solid var(--border);
  }

  .who {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1 1 160px;
  }

  .actions {
    margin-left: auto;
  }

  .actions,
  .buttons {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .actions button {
    font-size: 14px;
    padding: 6px 10px;
  }

  .swatches {
    display: flex;
    gap: 3px;
  }

  .swatch {
    width: 8px;
    height: 28px;
    border-radius: 4px;
    background: var(--lane-color);
    border: 1px solid var(--border);
  }

  .form {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 16px;
  }

  .form h3 {
    margin: 0;
  }

  fieldset {
    display: flex;
    flex-direction: column;
    gap: 10px;
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 10px 12px 12px;
    margin: 0;
  }

  legend {
    padding: 0 6px;
    font-weight: 600;
  }

  .form label {
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: 1;
    min-width: 0;
  }

  .form label.check {
    flex-direction: row;
    align-items: center;
  }

  .form input:not([type='checkbox']):not([type='color']),
  .form select {
    box-sizing: border-box;
    width: 100%;
  }

  .form input[type='color'] {
    box-sizing: border-box;
    width: 100%;
    height: 42px;
    padding: 4px;
  }

  .lane {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 8px 12px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--border);
  }

  .lane > strong {
    flex: 1 0 100%;
  }

  .lane > label:not(.narrow) {
    flex: 1 1 160px;
  }

  .lane .narrow {
    flex: 0 1 140px;
  }

  .pair {
    display: flex;
    gap: 12px;
  }

  .chaos-pin {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 8px;
  }

  .chaos-pin > label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 13px;
    color: var(--muted);
  }

  .chaos-button {
    display: flex;
    gap: 12px;
    align-items: end;
  }

  .wiring {
    flex: 1 0 100%;
    display: flex;
    flex-wrap: wrap;
    gap: 8px 12px;
  }

  .pin {
    margin: 0;
    padding: 6px 10px 10px;
    border: 1px solid var(--border);
    border-radius: 8px;
  }

  .pin legend {
    color: var(--muted);
    font-size: 14px;
  }

  .pin-fields {
    display: flex;
    gap: 8px;
    align-items: end;
  }

  .pin label {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .pin input {
    width: 80px;
  }

  .problems {
    margin: 0;
    padding-left: 20px;
    color: var(--paused-fg);
  }

  .muted {
    color: var(--muted);
  }
</style>
