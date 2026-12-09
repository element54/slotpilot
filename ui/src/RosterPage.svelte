<script lang="ts">
  import ClashList from './ClashList.svelte'
  import ScaleInput from './ScaleInput.svelte'
  import { formatScale } from './lib/scale'
  import {
    ApiError,
    apiErrorText,
    MAX_PHOTO_BYTES,
    rosterExportUrl,
    type Api,
    type Car,
    type CarInput,
    type Driver,
    type DriverInput,
    type ImportCounts,
  } from './lib/api'
  import type { MessageKey, Params } from './lib/i18n'
  import { suggestShortName } from './lib/lanes'
  import {
    allChoices,
    replaceList,
    rosterClashes,
    rosterNames,
    type Clash,
    type ClashChoice,
    type RosterKind,
  } from './lib/transfer'
  import { preparePhoto, PhotoProblem } from './lib/photo'

  interface Props {
    /** Whether the page shows the drivers or the cars. */
    kind: RosterKind
    api: Api
    t: (key: MessageKey, params?: Params) => string
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void
  }

  let { kind, api, t, onloginchange }: Props = $props()

  let drivers = $state<Driver[]>([])
  let cars = $state<Car[]>([])
  let error = $state<string | null>(null)

  const emptyDriver = (): DriverInput => ({ name: '', short_name: '', spoken_name: null })
  const emptyCar = (): CarInput => ({
    name: '',
    maker: null,
    model: null,
    scale: null,
    class: null,
  })

  /** The driver being edited (`null`: a new one) and the form's values. */
  let editingDriver = $state<number | null>(null)
  let driver = $state<DriverInput>(emptyDriver())
  /** Whether the short name still follows the name as it is typed. */
  let shortNameSuggested = $state(true)

  let editingCar = $state<number | null>(null)
  let car = $state<CarInput>(emptyCar())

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
      ;[drivers, cars] = await Promise.all([api.drivers(), api.cars()])
    } catch (reason) {
      error ??= failed(reason)
    }
    return ok
  }

  void change(async () => {})

  /** A roster file waiting for the clash choices, and what was imported. */
  let pending = $state<{ file: unknown; clashes: Clash[] } | null>(null)
  let choices = $state<Record<string, ClashChoice>>({})
  let notice = $state<string | null>(null)

  async function chooseImport(input: HTMLInputElement) {
    const chosen = input.files?.[0]
    input.value = ''
    if (!chosen) return
    error = null
    notice = null
    let file: unknown = null
    try {
      file = JSON.parse(await chosen.text())
    } catch {
      file = null
    }
    const names = rosterNames(kind, file)
    if (names === null) {
      error = t(kind === 'drivers' ? 'roster.import_not_drivers' : 'roster.import_not_cars', {
        file: chosen.name,
      })
      return
    }
    if (names.length === 0) {
      error = t(kind === 'drivers' ? 'roster.import_no_drivers' : 'roster.import_no_cars', {
        file: chosen.name,
      })
      return
    }
    const clashes = rosterClashes(names, kind === 'drivers' ? drivers : cars)
    if (clashes.length === 0) {
      void runImport(file, [])
    } else {
      choices = allChoices(clashes, 'skip')
      pending = { file, clashes }
    }
  }

  async function runImport(file: unknown, clashes: Clash[]) {
    pending = null
    let counts: ImportCounts | null = null
    await change(async () => {
      counts = await api.importRoster(kind, file, replaceList(clashes, choices))
    })
    if (counts !== null) notice = importText(counts)
  }

  function importText(counts: ImportCounts): string {
    return t(kind === 'drivers' ? 'roster.imported_drivers' : 'roster.imported_cars', {
      created: counts.created,
      replaced: counts.replaced,
      skipped: counts.skipped,
    })
  }

  function nameTyped() {
    if (shortNameSuggested) driver.short_name = suggestShortName(driver.name) ?? ''
  }

  function editDriver(existing: Driver) {
    editingDriver = existing.id
    driver = {
      name: existing.name,
      short_name: existing.short_name,
      spoken_name: existing.spoken_name,
    }
    shortNameSuggested = false
  }

  function resetDriver() {
    editingDriver = null
    driver = emptyDriver()
    shortNameSuggested = true
  }

  async function saveDriver(event: SubmitEvent) {
    event.preventDefault()
    const input = { ...driver, spoken_name: driver.spoken_name?.trim() || null }
    const id = editingDriver
    const saved = await change(() =>
      id === null ? api.createDriver(input) : api.updateDriver(id, input),
    )
    if (saved) resetDriver()
  }

  function deleteDriver(existing: Driver) {
    if (!window.confirm(t('roster.confirm_delete', { name: existing.name }))) return
    void change(() => api.deleteDriver(existing.id)).then(() => {
      if (editingDriver === existing.id) resetDriver()
    })
  }

  /** The driver whose photo is being converted, if any. */
  let preparingPhoto = $state<number | null>(null)

  async function uploadPhoto(existing: Driver, input: HTMLInputElement) {
    const file = input.files?.[0]
    input.value = ''
    if (!file) return
    error = null
    preparingPhoto = existing.id
    let photo: Blob
    try {
      photo = await preparePhoto(file)
    } catch (reason) {
      const problem = reason instanceof PhotoProblem ? reason.reason : 'convert_failed'
      error =
        problem === 'too_large'
          ? t('api_error.photo_too_large', { mib: MAX_PHOTO_BYTES / 1024 / 1024 })
          : problem === 'unsupported'
            ? t('api_error.unsupported_photo')
            : t('roster.photo_convert_failed')
      return
    } finally {
      preparingPhoto = null
    }
    void change(() => api.uploadPhoto(existing.id, photo))
  }

  function editCar(existing: Car) {
    editingCar = existing.id
    const { id: _, ...input } = existing
    car = input
  }

  function resetCar() {
    editingCar = null
    car = emptyCar()
  }

  /** Empty text fields mean "not set". */
  function cleanCar(input: CarInput): CarInput {
    const text = (value: string | null) => value?.trim() || null
    return {
      name: input.name,
      maker: text(input.maker),
      model: text(input.model),
      scale: input.scale,
      class: text(input.class),
    }
  }

  async function saveCar(event: SubmitEvent) {
    event.preventDefault()
    const input = cleanCar(car)
    const id = editingCar
    const saved = await change(() =>
      id === null ? api.createCar(input) : api.updateCar(id, input),
    )
    if (saved) resetCar()
  }

  function deleteCar(existing: Car) {
    if (!window.confirm(t('roster.confirm_delete', { name: existing.name }))) return
    void change(() => api.deleteCar(existing.id)).then(() => {
      if (editingCar === existing.id) resetCar()
    })
  }

  function carDetails(existing: Car): string {
    const maker = [existing.maker, existing.model].filter(Boolean).join(' ')
    const scale = existing.scale === null ? null : formatScale(existing.scale)
    return [maker, scale, existing.class].filter(Boolean).join(' · ')
  }
</script>

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}
{#if notice}
  <p class="success" role="status">{notice}</p>
{/if}

<div class="transfer">
  <a class="button" href={rosterExportUrl(kind, 'json')} download>
    {t(kind === 'drivers' ? 'roster.export_json_photos' : 'roster.export_json')}
  </a>
  <a class="button" href={rosterExportUrl(kind, 'csv')} download>{t('roster.export_csv')}</a>
  <label class="button">
    {t('roster.import')}
    <input
      type="file"
      accept="application/json,.json"
      hidden
      onchange={(event) => chooseImport(event.currentTarget)}
    />
  </label>
</div>

{#if pending}
  {@const waiting = pending}
  <ClashList
    items={waiting.clashes.map((clash) => ({ key: clash.key, label: clash.name }))}
    bind:choices
    {t}
    onconfirm={() => runImport(waiting.file, waiting.clashes)}
    oncancel={() => (pending = null)}
  />
{/if}

<section class="roster">
  {#if kind === 'drivers'}
    <div class="panel">
      <h2>{t('roster.drivers')}</h2>
      {#if drivers.length === 0}
        <p class="muted">{t('roster.no_drivers')}</p>
      {:else}
        <ul class="list">
          {#each drivers as existing (existing.id)}
            <li>
              {#if existing.photo}
                <img class="avatar" src={existing.photo} alt="" />
              {:else}
                <span class="avatar">{existing.short_name}</span>
              {/if}
              <div class="who">
                <strong>{existing.name}</strong>
                <span class="muted">
                  {[existing.short_name, existing.spoken_name && `„${existing.spoken_name}“`]
                    .filter(Boolean)
                    .join(' · ')}
                </span>
              </div>
              <div class="actions">
                <label class="button">
                  {preparingPhoto === existing.id ? t('roster.photo_preparing') : t('roster.photo_choose')}
                  <input
                    type="file"
                    accept="image/jpeg,image/png,image/webp,image/heic,image/heif,.heic,.heif"
                    hidden
                    disabled={preparingPhoto !== null}
                    onchange={(event) => void uploadPhoto(existing, event.currentTarget)}
                  />
                </label>
                {#if existing.photo}
                  <button onclick={() => change(() => api.deletePhoto(existing.id))}>
                    {t('roster.photo_remove')}
                  </button>
                {/if}
                <button onclick={() => editDriver(existing)}>{t('roster.edit')}</button>
                <button onclick={() => deleteDriver(existing)}>{t('roster.delete')}</button>
              </div>
            </li>
          {/each}
        </ul>
      {/if}

      <form class="form" onsubmit={saveDriver}>
        <h3>{editingDriver === null ? t('roster.new_driver') : t('roster.edit_driver')}</h3>
        <label>
          <span>{t('driver.name')}</span>
          <input bind:value={driver.name} oninput={nameTyped} required autocomplete="off" />
        </label>
        <label>
          <span>{t('driver.short_name')}</span>
          <input
            bind:value={driver.short_name}
            oninput={() => (shortNameSuggested = false)}
            required
            minlength="3"
            maxlength="3"
            autocomplete="off"
          />
        </label>
        <label>
          <span>{t('driver.spoken_name')}</span>
          <input
            value={driver.spoken_name ?? ''}
            oninput={(event) => (driver.spoken_name = event.currentTarget.value)}
            placeholder={t('driver.spoken_name_hint')}
            autocomplete="off"
          />
        </label>
        <div class="buttons">
          <button class="primary" type="submit">{t('action.save')}</button>
          {#if editingDriver !== null}
            <button type="button" onclick={resetDriver}>{t('action.cancel')}</button>
          {/if}
        </div>
      </form>
    </div>
  {:else}
    <div class="panel">
      <h2>{t('roster.cars')}</h2>
      {#if cars.length === 0}
        <p class="muted">{t('roster.no_cars')}</p>
      {:else}
        <ul class="list">
          {#each cars as existing (existing.id)}
            <li>
              <div class="who">
                <strong>{existing.name}</strong>
                <span class="muted">{carDetails(existing)}</span>
              </div>
              <div class="actions">
                <button onclick={() => editCar(existing)}>{t('roster.edit')}</button>
                <button onclick={() => deleteCar(existing)}>{t('roster.delete')}</button>
              </div>
            </li>
          {/each}
        </ul>
      {/if}

      <form class="form" onsubmit={saveCar}>
        <h3>{editingCar === null ? t('roster.new_car') : t('roster.edit_car')}</h3>
        <label>
          <span>{t('car.name')}</span>
          <input bind:value={car.name} required autocomplete="off" />
        </label>
        <div class="pair">
          <label>
            <span>{t('car.maker')}</span>
            <input
              value={car.maker ?? ''}
              oninput={(e) => (car.maker = e.currentTarget.value)}
              autocomplete="off"
            />
          </label>
          <label>
            <span>{t('car.model')}</span>
            <input
              value={car.model ?? ''}
              oninput={(e) => (car.model = e.currentTarget.value)}
              autocomplete="off"
            />
          </label>
        </div>
        <div class="pair">
          <label>
            <span>{t('car.scale')}</span>
            <ScaleInput id="car-scale" bind:value={car.scale} placeholder="32" />
          </label>
          <label>
            <span>{t('car.class')}</span>
            <input
              value={car.class ?? ''}
              oninput={(e) => (car.class = e.currentTarget.value)}
              placeholder="GT3"
              autocomplete="off"
            />
          </label>
        </div>
        <div class="buttons">
          <button class="primary" type="submit">{t('action.save')}</button>
          {#if editingCar !== null}
            <button type="button" onclick={resetCar}>{t('action.cancel')}</button>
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

  .roster {
    max-width: 760px;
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

  .actions button,
  .actions .button {
    font-size: 14px;
    padding: 6px 10px;
  }

  .avatar {
    width: 44px;
    height: 44px;
    flex: none;
    border-radius: 50%;
    object-fit: cover;
    display: grid;
    place-items: center;
    font-size: 13px;
    font-weight: 700;
    background: var(--bg);
    border: 1px solid var(--border);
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

  .form {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 16px;
  }

  .form h3 {
    margin: 0;
  }

  .form label {
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: 1;
    min-width: 0;
  }

  .form input {
    box-sizing: border-box;
    width: 100%;
  }

  .pair {
    display: flex;
    gap: 12px;
  }

  .muted {
    color: var(--muted);
  }
</style>
