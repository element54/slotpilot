<script lang="ts">
  // Builds the link of a race view: lanes first, then the design, theme,
  // language, speech output and signal tones. The link, or a preset saved in the service,
  // opens the view on any display without a login; both come with a QR code.
  import { confirmDialog } from '../lib/confirm';
  import Logo from '../Logo.svelte';
  import { untrack } from 'svelte';
  import {
    Api,
    apiErrorText,
    qrUrl,
    type Me,
    type Preset,
    voicesFor,
    type Voice,
  } from '../lib/api';
  import { Connection, serviceUrl } from '../lib/connection.svelte';
  import { browserSynth, speechHint } from '../lib/speech';
  import {
    detectLanguage,
    languages,
    translate,
    type Language,
    type MessageKey,
    type Params,
  } from '../lib/i18n';
  import { laneLabel } from '../lib/lanes';
  import { initialTheme, type Theme } from '../lib/theme';
  import {
    designs,
    MAX_LANES,
    presetUrl,
    presetSettings,
    showsLanes,
    toggleLane,
    viewFromPreset,
    viewUrl,
    type Design,
    type ViewDraft,
    type ViewSettings,
  } from '../lib/views/route';
  import { sayKinds, toggleSay, type SayKind } from '../lib/views/say';
  import { isToneKind, toggleTone, type ToneKind } from '../lib/views/signals';
  import { speedModes, type SpeedMode } from '../lib/views/speed';

  let { initial }: { initial: ViewDraft } = $props();

  // The page itself uses this browser's language and theme.
  const uiLanguage = detectLanguage(localStorage.getItem('language'), navigator.languages);
  document.documentElement.lang = uiLanguage;
  document.documentElement.dataset.theme = initialTheme(
    localStorage.getItem('theme'),
    window.matchMedia('(prefers-color-scheme: dark)').matches,
  );
  const t = (key: MessageKey, params?: Params) => translate(uiLanguage, key, params);

  const connection = new Connection(serviceUrl(window.location));
  const trackLanes = $derived(connection.snapshot?.track.lanes ?? []);
  /** Without a connection, offer every lane a track can have. */
  const laneCount = $derived(trackLanes.length || MAX_LANES);

  // The link may bring a choice to start from; the page does not follow
  // later changes of it.
  const start = untrack(() => $state.snapshot(initial));
  let lanes = $state<number[] | null>(start.lanes);
  let design = $state<Design>(start.design ?? 'tv');
  let theme = $state<Theme | null>(start.theme);
  let language = $state<Language | null>(start.language);
  let sound = $state(start.sound);
  let say = $state<SayKind[]>(start.say);
  let tones = $state<ToneKind[]>(start.tones);
  let speed = $state<SpeedMode>(start.speed);
  let winner = $state(start.winner);

  const settings: ViewSettings = $derived({
    design,
    lanes,
    theme,
    language,
    sound,
    say,
    tones,
    speed,
    winner,
  });
  const chosen = (lane: number) => lanes === null || lanes.includes(lane);
  const address = $derived(viewUrl(settings));
  const origin = window.location.origin;
  const link = $derived(`${origin}${address}`);
  const empty = $derived(lanes !== null && lanes.length === 0);

  const api = new Api();

  /** The voices of the service; `null` while loading. */
  let voices = $state<Voice[] | null>(null);
  api.voices().then(
    (list) => (voices = list),
    () => (voices = []),
  );

  /** What to say about the speech of the view, in the language it speaks. */
  const voiceHint = $derived(
    speechHint(
      connection.status?.speech.output ?? 'auto',
      voices === null ? null : voicesFor(voices, language ?? uiLanguage).length > 0,
      browserSynth() !== null,
    ),
  );

  // Presets: displays open them without a login; race control and
  // administrators save them.
  let me = $state<Me | null>(null);
  let presets = $state<Preset[]>([]);
  /** The preset loaded or saved last; its link and QR code are shown. */
  let current = $state<Preset | null>(null);
  let presetName = $state('');
  let presetError = $state<string | null>(null);
  let presetSaved = $state(false);
  const loggedIn = $derived(me?.state === 'logged_in');
  const presetLink = $derived(current ? `${origin}${presetUrl(current.slug)}` : null);

  api.me().then(
    async (answer) => {
      me = answer;
      if (answer.state === 'logged_in') await refreshPresets();
    },
    () => (me = null),
  );

  async function refreshPresets() {
    try {
      presets = await api.presets();
    } catch (error) {
      presetError = apiErrorText(error, t);
    }
  }

  function loadPreset(preset: Preset) {
    const loaded = viewFromPreset(preset.settings);
    lanes = loaded.lanes;
    design = loaded.design;
    theme = loaded.theme;
    language = loaded.language;
    sound = loaded.sound;
    say = loaded.say;
    tones = loaded.tones;
    speed = loaded.speed;
    winner = loaded.winner;
    current = preset;
    presetName = preset.name;
    presetError = null;
  }

  async function savePreset(update: boolean) {
    presetError = null;
    try {
      const values = presetSettings(settings);
      const saved =
        update && current
          ? await api.updatePreset(current.slug, presetName, values)
          : await api.createPreset(presetName, values);
      current = saved;
      presetName = saved.name;
      presetSaved = true;
      setTimeout(() => (presetSaved = false), 2_000);
      await refreshPresets();
    } catch (error) {
      presetError = apiErrorText(error, t);
    }
  }

  async function deletePreset(preset: Preset) {
    const question = t('view.preset_confirm_delete', { name: preset.name });
    if (!(await confirmDialog(t, question, { confirm: t('action.delete'), danger: true }))) return;
    presetError = null;
    try {
      await api.deletePreset(preset.slug);
      if (current?.slug === preset.slug) current = null;
      await refreshPresets();
    } catch (error) {
      presetError = apiErrorText(error, t);
    }
  }

  let copied = $state(false);
  let linkField: HTMLInputElement | undefined = $state();

  async function copy() {
    try {
      await navigator.clipboard.writeText(link);
      copied = true;
      setTimeout(() => (copied = false), 2_000);
    } catch {
      // No clipboard outside secure contexts (plain http on the LAN):
      // select the link so that it can be copied by hand.
      linkField?.select();
    }
  }

  const laneNumber = (number: number) => t('lane.name', { number });
</script>

<main>
  <header>
    <Logo />
    <h1>{t('view.chooser_title')}</h1>
    <a class="button back" href="/">{t('auth.back')}</a>
  </header>
  <p class="hint">{t('view.chooser_hint')}</p>

  {#if showsLanes(design)}
    <fieldset>
      <legend>{t('view.lanes')}</legend>
      <label class="check">
        <input
          type="checkbox"
          checked={lanes === null}
          onchange={() => (lanes = lanes === null ? [] : null)}
        />
        {t('view.all_lanes')}
      </label>
      <div class="lanes">
        {#each Array.from({ length: laneCount }, (_, index) => index) as lane (lane)}
          <label class="check lane" style:--lane-color={trackLanes[lane]?.color ?? 'transparent'}>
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
  {/if}

  <fieldset>
    <legend>{t('view.design')}</legend>
    <div class="options">
      {#each designs as option (option)}
        <label class="check">
          <input type="radio" name="design" value={option} bind:group={design} />
          {t(`view.design.${option}`)}
        </label>
      {/each}
    </div>
  </fieldset>
  {#if !showsLanes(design)}
    <p class="hint">{t('view.chaos_hint')}</p>
  {/if}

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
    {#if showsLanes(design)}
      <label>
        <span>{t('view.speed')}</span>
        <select bind:value={speed}>
          {#each speedModes as mode (mode)}
            <option value={mode}>{t(`view.speed.${mode}`)}</option>
          {/each}
        </select>
      </label>
    {/if}
  </div>

  {#if showsLanes(design)}
    <label class="check">
      <input type="checkbox" bind:checked={winner} />
      {t('view.winner_screen')}
    </label>

    <fieldset>
      <legend>{t('view.sound')}</legend>
      <label class="check">
        <input type="checkbox" bind:checked={sound} />
        {t('view.sound_on_display')}
      </label>
      {#if sound}
        {#if voiceHint !== null}
          <p class="hint">{t(`view.voice.${voiceHint}`)}</p>
        {/if}
        <div class="table-frame compact fit">
          <table class="say">
            <thead>
              <tr>
                <th scope="col">{t('view.say')}</th>
                <th scope="col">{t('view.say.speech')}</th>
                <th scope="col">{t('view.say.tone')}</th>
              </tr>
            </thead>
            <tbody>
              {#each sayKinds as kind (kind)}
                {@const label = t(`view.say.${kind}`)}
                <tr>
                  <th scope="row">{label}</th>
                  {#if kind === 'start_lights'}
                    <!-- The start lights only beep; their choice stays in `say`
                       so older links and presets keep working. -->
                    <td></td>
                    <td>
                      <input
                        type="checkbox"
                        aria-label={`${label}: ${t('view.say.tone')}`}
                        checked={say.includes(kind)}
                        onchange={() => (say = toggleSay(say, kind))}
                      />
                    </td>
                  {:else}
                    <td>
                      <input
                        type="checkbox"
                        aria-label={`${label}: ${t('view.say.speech')}`}
                        checked={say.includes(kind)}
                        onchange={() => (say = toggleSay(say, kind))}
                      />
                    </td>
                    <td>
                      {#if isToneKind(kind)}
                        <input
                          type="checkbox"
                          aria-label={`${label}: ${t('view.say.tone')}`}
                          checked={tones.includes(kind)}
                          onchange={() => (tones = toggleTone(tones, kind))}
                        />
                      {/if}
                    </td>
                  {/if}
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </fieldset>
  {/if}

  <div class="link">
    <label>
      <span>{t('view.link')}</span>
      <input
        readonly
        value={link}
        bind:this={linkField}
        onfocus={(event) => event.currentTarget.select()}
      />
    </label>
    <div class="actions">
      <button onclick={copy} disabled={empty}>{copied ? t('view.copied') : t('view.copy')}</button>
      {#if empty}
        <button class="primary" disabled>{t('view.open')}</button>
      {:else}
        <a class="button primary" href={address}>{t('view.open')}</a>
      {/if}
    </div>
    {#if !empty}
      <img class="qr" src={qrUrl(link)} alt={t('view.qr_alt', { link })} width="180" height="180" />
    {/if}
  </div>

  <fieldset>
    <legend>{t('view.presets')}</legend>
    <p class="hint">{t('view.presets_hint')}</p>
    {#if !loggedIn}
      <p class="hint">
        {t('view.presets_login')}
        <a href="/">{t('auth.back')}</a>
      </p>
    {:else}
      {#if presets.length === 0}
        <p class="hint">{t('view.presets_none')}</p>
      {:else}
        <ul class="presets">
          {#each presets as preset (preset.slug)}
            <li class:current={current?.slug === preset.slug}>
              <span class="name">{preset.name}</span>
              <button onclick={() => loadPreset(preset)}>{t('view.preset_load')}</button>
              <a class="button" href={presetUrl(preset.slug)}>{t('view.preset_open')}</a>
              <button onclick={() => deletePreset(preset)}>{t('view.preset_delete')}</button>
            </li>
          {/each}
        </ul>
      {/if}
      <div class="save">
        <label>
          <span>{t('view.preset_name')}</span>
          <input bind:value={presetName} maxlength="60" />
        </label>
        <div class="actions">
          <button
            class="primary"
            onclick={() => savePreset(false)}
            disabled={empty || presetName.trim() === ''}
          >
            {t('view.preset_save')}
          </button>
          {#if current}
            <button onclick={() => savePreset(true)} disabled={empty || presetName.trim() === ''}>
              {t('view.preset_update', { name: current.name })}
            </button>
          {/if}
          {#if presetSaved}
            <span class="saved">{t('view.preset_saved')}</span>
          {/if}
        </div>
      </div>
      {#if presetError}
        <p class="error">{presetError}</p>
      {/if}
    {/if}
    {#if current && presetLink}
      <div class="link">
        <label>
          <span>{t('view.preset_link', { name: current.name })}</span>
          <input readonly value={presetLink} onfocus={(event) => event.currentTarget.select()} />
        </label>
        <img
          class="qr"
          src={qrUrl(presetLink)}
          alt={t('view.qr_alt', { link: presetLink })}
          width="180"
          height="180"
        />
      </div>
    {/if}
  </fieldset>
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

  h1 {
    margin: 0;
    font-size: var(--text-2xl);
  }

  .back {
    margin-left: auto;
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
    font-size: var(--text-md);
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
    font-size: var(--text-base);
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
    font-size: var(--text-base);
  }

  .actions {
    display: flex;
    gap: 12px;
    align-items: center;
    flex-wrap: wrap;
  }

  .say tbody th {
    color: inherit;
    font-weight: normal;
  }

  .say td {
    text-align: center;
  }

  .say input {
    cursor: pointer;
  }

  .save label {
    color: var(--muted);
    font-size: var(--text-base);
    font-weight: 600;
  }

  .qr {
    align-self: flex-start;
    border-radius: 8px;
    border: 1px solid var(--border);
  }

  .presets {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .presets li {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    padding: 8px 10px;
    border-radius: 10px;
    border: 1px solid transparent;
  }

  .presets li.current {
    border-color: var(--accent);
  }

  .presets .name {
    flex: 1;
    font-weight: 600;
  }

  .save {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .save label {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .saved {
    color: var(--running-fg);
  }
</style>
