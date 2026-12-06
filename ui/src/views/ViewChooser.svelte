<script lang="ts">
  // Builds the link of a race view: lanes first, then the design, theme
  // and language. The link opens the view on any display without a login.
  import { untrack } from 'svelte'
  import { Connection, serviceUrl } from '../lib/connection.svelte'
  import {
    detectLanguage,
    languages,
    translate,
    type Language,
    type MessageKey,
    type Params,
  } from '../lib/i18n'
  import { laneLabel } from '../lib/lanes'
  import { initialTheme, type Theme } from '../lib/theme'
  import {
    designs,
    MAX_LANES,
    toggleLane,
    viewSearch,
    type Design,
    type ViewDraft,
  } from '../lib/views/route'

  let { initial }: { initial: ViewDraft } = $props()

  // The page itself uses this browser's language and theme.
  const uiLanguage = detectLanguage(localStorage.getItem('language'), navigator.languages)
  document.documentElement.lang = uiLanguage
  document.documentElement.dataset.theme = initialTheme(
    localStorage.getItem('theme'),
    window.matchMedia('(prefers-color-scheme: dark)').matches,
  )
  const t = (key: MessageKey, params?: Params) => translate(uiLanguage, key, params)

  const connection = new Connection(serviceUrl(window.location))
  const trackLanes = $derived(connection.snapshot?.track.lanes ?? [])
  /** Without a connection, offer every lane a track can have. */
  const laneCount = $derived(trackLanes.length || MAX_LANES)

  // The link may bring a choice to start from; the page does not follow
  // later changes of it.
  const start = untrack(() => $state.snapshot(initial))
  let lanes = $state<number[] | null>(start.lanes)
  let design = $state<Design>(start.design ?? 'tv')
  let theme = $state<Theme | null>(start.theme)
  let language = $state<Language | null>(start.language)

  const chosen = (lane: number) => lanes === null || lanes.includes(lane)
  const search = $derived(viewSearch({ design, lanes, theme, language }))
  const link = $derived(`${window.location.origin}${window.location.pathname}${search}`)
  const empty = $derived(lanes !== null && lanes.length === 0)

  let copied = $state(false)
  let linkField: HTMLInputElement | undefined = $state()

  async function copy() {
    try {
      await navigator.clipboard.writeText(link)
      copied = true
      setTimeout(() => (copied = false), 2_000)
    } catch {
      // No clipboard outside secure contexts (plain http on the LAN):
      // select the link so that it can be copied by hand.
      linkField?.select()
    }
  }

  const laneNumber = (number: number) => t('lane.name', { number })
</script>

<main>
  <header>
    <div class="brand">Slot<span>Pilot</span></div>
    <h1>{t('view.chooser_title')}</h1>
    <a class="button back" href={window.location.pathname}>{t('auth.back')}</a>
  </header>
  <p class="hint">{t('view.chooser_hint')}</p>

  <fieldset>
    <legend>{t('view.lanes')}</legend>
    <label class="choice">
      <input type="checkbox" checked={lanes === null} onchange={() => (lanes = lanes === null ? [] : null)} />
      {t('view.all_lanes')}
    </label>
    <div class="lanes">
      {#each Array.from({ length: laneCount }, (_, index) => index) as lane (lane)}
        <label class="choice lane" style:--lane-color={trackLanes[lane]?.color ?? 'transparent'}>
          <input
            type="checkbox"
            checked={chosen(lane)}
            onchange={() => (lanes = toggleLane(lanes, lane, laneCount))}
          />
          <span class="swatch">{lane + 1}</span>
          {laneLabel(trackLanes, lane, laneNumber)}
        </label>
      {/each}
    </div>
  </fieldset>

  <fieldset>
    <legend>{t('view.design')}</legend>
    <div class="options">
      {#each designs as option (option)}
        <label class="choice">
          <input type="radio" name="design" value={option} bind:group={design} />
          {t(`view.design.${option}`)}
        </label>
      {/each}
    </div>
  </fieldset>

  <div class="selects">
    <label>
      <span>{t('view.theme')}</span>
      <select bind:value={theme}>
        <option value={null}>{t('view.theme.auto')}</option>
        <option value="light">{t('settings.theme.light')}</option>
        <option value="dark">{t('settings.theme.dark')}</option>
      </select>
    </label>
    <label>
      <span>{t('view.language')}</span>
      <select bind:value={language}>
        <option value={null}>{t('view.language.auto')}</option>
        {#each languages as code (code)}
          <option value={code}>{t(`language.${code}`)}</option>
        {/each}
      </select>
    </label>
  </div>

  <div class="link">
    <label>
      <span>{t('view.link')}</span>
      <input readonly value={link} bind:this={linkField} onfocus={(event) => event.currentTarget.select()} />
    </label>
    <div class="actions">
      <button onclick={copy} disabled={empty}>{copied ? t('view.copied') : t('view.copy')}</button>
      {#if empty}
        <button class="primary" disabled>{t('view.open')}</button>
      {:else}
        <a class="button primary" href={search}>{t('view.open')}</a>
      {/if}
    </div>
  </div>
</main>

<style>
  main {
    max-width: 820px;
    margin: 0 auto;
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 20px;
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

  h1 {
    margin: 0;
    font-size: 22px;
  }

  .back {
    margin-left: auto;
  }

  .hint {
    margin: 0;
    color: var(--muted);
  }

  fieldset {
    margin: 0;
    padding: 16px 20px;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  legend {
    padding: 0 6px;
    color: var(--muted);
    font-weight: 600;
  }

  .lanes,
  .options {
    display: flex;
    flex-wrap: wrap;
    gap: 10px 20px;
  }

  .choice {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }

  .swatch {
    display: inline-grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--lane-color);
    color: var(--on-lane);
    font-weight: 800;
    font-size: 14px;
  }

  .selects {
    display: flex;
    gap: 16px;
    flex-wrap: wrap;
  }

  .selects label,
  .link label {
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--muted);
    font-size: 15px;
    font-weight: 600;
  }

  .selects select {
    min-width: 220px;
  }

  .link {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .link input {
    font-family: var(--font-mono);
    font-size: 15px;
  }

  .actions {
    display: flex;
    gap: 12px;
  }
</style>
