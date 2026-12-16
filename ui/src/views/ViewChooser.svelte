<script lang="ts">
  // Two tabs: the saved views (presets), listed for everyone to open or
  // show as a QR code, and setting up a view, which builds its link: lanes
  // first, then the design, theme, language, speech output and signal
  // tones. The link, or a preset saved in the service, opens the view on
  // any display without a login; both come with a QR code, shown large in
  // an overlay when clicked. Links and QR codes carry the address displays
  // reach the service at where the page's own would not do (`linkBase`).
  import HelpTip from '../HelpTip.svelte';
  import { confirmDialog } from '../lib/confirm';
  import Logo from '../Logo.svelte';
  import QrDialog from '../QrDialog.svelte';
  import Tabs from '../Tabs.svelte';
  import { chooserTabs, initialTab, type ChooserTab } from '../lib/views/chooser';
  import { linkBase } from '../lib/displayAddress';
  import { pageUrl } from '../lib/menu';
  import { can, roleOf } from '../lib/permissions';
  import { untrack } from 'svelte';
  import {
    Api,
    apiErrorText,
    qrUrl,
    type DisplayAddress,
    type Me,
    type Preset,
    voicesFor,
    type Voice,
  } from '../lib/api';
  import { Connection, serviceUrl } from '../lib/connection.svelte';
  import { browserSynth, speechHint } from '../lib/speech';
  import { languages, translate, type Language, type MessageKey, type Params } from '../lib/i18n';
  import { browserLanguage, browserTheme, showPageIn } from '../lib/look';
  import { laneLabel } from '../lib/lanes';
  import type { Theme } from '../lib/theme';
  import {
    designs,
    MAX_LANES,
    presetUrl,
    presetSettings,
    showsLanes,
    showsTrackLogo,
    toggleLane,
    viewFromPreset,
    viewUrl,
    type Design,
    type ViewDraft,
    type ViewSettings,
  } from '../lib/views/route';
  import { sayKinds, toggleSay, type SayKind } from '../lib/views/say';
  import { hasSlideshow } from '../lib/views/slideshow';
  import { hasRainEffect } from '../lib/views/rain';
  import { isToneKind, toggleTone, type ToneKind } from '../lib/views/signals';
  import { speedModes, type SpeedMode } from '../lib/views/speed';

  let { initial }: { initial: ViewDraft } = $props();

  // The page itself uses this browser's language and theme.
  const uiLanguage = browserLanguage();
  showPageIn(uiLanguage, browserTheme());
  const t = (key: MessageKey, params?: Params) => translate(uiLanguage, key, params);

  const connection = new Connection(serviceUrl(window.location), 'chooser');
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
  let startLights = $state(start.startLights);
  let trackLogo = $state(start.trackLogo);
  let ownSounds = $state(start.ownSounds);
  let slideshow = $state(start.slideshow);
  let rain = $state(start.rain);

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
    startLights,
    trackLogo,
    ownSounds,
    slideshow,
    rain,
  });
  const chosen = (lane: number) => lanes === null || lanes.includes(lane);
  const address = $derived(viewUrl(settings));
  const api = new Api();

  /** Where displays reach the service; `null` until known. */
  let display = $state<DisplayAddress | null>(null);
  api.displayAddress().then(
    (answer) => (display = answer),
    () => (display = null),
  );
  /** Where links and QR codes point: the page itself opens them here. */
  const base = $derived(linkBase(window.location, display));
  const origin = $derived(base.origin);
  const link = $derived(`${origin}${address}`);
  const empty = $derived(lanes !== null && lanes.length === 0);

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

  // Presets: anyone lists and opens them; race control and administrators
  // save, change and delete them.
  let me = $state<Me | null>(null);
  let presets = $state<Preset[]>([]);
  /** The tab shown; `null` until the presets have been loaded once. */
  let tab = $state<ChooserTab | null>(null);
  /** What the QR overlay shows, if it is open. */
  let enlarged = $state<{ link: string; name: string | null } | null>(null);
  /** The preset loaded or saved last; its link and QR code are shown. */
  let current = $state<Preset | null>(null);
  let presetName = $state('');
  let presetError = $state<string | null>(null);
  let presetSaved = $state(false);
  const mayManage = $derived(can(roleOf(me), 'manage_presets'));
  const presetLink = $derived(current ? `${origin}${presetUrl(current.slug)}` : null);
  const linkOf = (preset: Preset) => `${origin}${presetUrl(preset.slug)}`;

  api.me().then(
    (answer) => (me = answer),
    () => (me = null),
  );
  refreshPresets().then((loaded) => (tab = initialTab(loaded ? presets : null)));

  /** Loads the presets again; false if that failed. */
  async function refreshPresets(): Promise<boolean> {
    try {
      presets = await api.presets();
      return true;
    } catch (error) {
      presetError = apiErrorText(error, t);
      return false;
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
    startLights = loaded.startLights;
    trackLogo = loaded.trackLogo;
    ownSounds = loaded.ownSounds;
    slideshow = loaded.slideshow;
    rain = loaded.rain;
    current = preset;
    presetName = preset.name;
    presetError = null;
  }

  /** Loads `preset` into the setup tab, to change and save it again. */
  function editPreset(preset: Preset) {
    loadPreset(preset);
    tab = 'setup';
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
</script>

{#snippet addressNote()}
  {#if base.kind === 'unreachable'}
    <p class="warning" role="status">
      {t('view.address.unreachable', { reason: t(`display_address.reason.${base.reason}`) })}
      <a href={pageUrl('network_settings')}>{t('view.address.settings_link')}</a>
    </p>
  {:else}
    <p class="hint">{t(`view.address.${base.kind}`, { address: base.origin })}</p>
  {/if}
{/snippet}

<main>
  <header>
    <Logo />
    <h1>{t('view.chooser_title')}<HelpTip {t} text={t('view.chooser_hint')} /></h1>
    <a class="button back" href="/">{t('auth.back')}</a>
  </header>

  {#if tab !== null}
    <Tabs
      tabs={chooserTabs.map((id) => ({ id, label: t(`view.tab.${id}`) }))}
      bind:selected={tab}
      label={t('view.tabs')}
      id="chooser"
    >
      <div class="tab-body">
        {#if tab === 'saved'}
          {#if presets.length === 0}
            <p class="hint">{t('view.presets_none')}</p>
          {:else}
            {@render addressNote()}
            <ul class="presets">
              {#each presets as preset (preset.slug)}
                <li class:current={current?.slug === preset.slug}>
                  <span class="name">{preset.name}</span>
                  <a class="button" href={presetUrl(preset.slug)}>{t('view.preset_open')}</a>
                  <button onclick={() => (enlarged = { link: linkOf(preset), name: preset.name })}>
                    {t('view.preset_qr')}
                  </button>
                  {#if mayManage}
                    <button onclick={() => editPreset(preset)}>{t('view.preset_edit')}</button>
                    <button onclick={() => deletePreset(preset)}>{t('view.preset_delete')}</button>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
          {#if presetError}
            <p class="error">{presetError}</p>
          {/if}
        {:else}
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
                  <label
                    class="check lane"
                    style:--lane-color={trackLanes[lane]?.color ?? 'transparent'}
                  >
                    <input
                      type="checkbox"
                      checked={chosen(lane)}
                      onchange={() => (lanes = toggleLane(lanes, lane, laneCount))}
                    />
                    <span class="swatch">{lane + 1}</span>
                    {laneLabel(trackLanes, lane, t)}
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
            <p class="hint">
              {t(design === 'bracket' ? 'view.bracket_hint' : 'view.chaos_hint')}
            </p>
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
            <label class="check">
              <input type="checkbox" bind:checked={startLights} />
              {t('view.start_lights')}
            </label>
          {/if}
          {#if hasSlideshow(design)}
            <label class="check">
              <input type="checkbox" bind:checked={slideshow} />
              {t('view.slideshow')}
            </label>
          {/if}
          {#if hasRainEffect(design)}
            <label class="check">
              <input type="checkbox" bind:checked={rain} />
              {t('view.rain')}
            </label>
          {/if}
          {#if showsTrackLogo(design, winner && showsLanes(design))}
            <label class="check">
              <input type="checkbox" bind:checked={trackLogo} />
              {t('view.track_logo')}
            </label>
          {/if}
          {#if showsLanes(design)}
            <fieldset>
              <legend>{t('view.sound')}</legend>
              <label class="check">
                <input type="checkbox" bind:checked={sound} />
                {t('view.sound_on_display')}
              </label>
              {#if sound}
                <div class="with-help">
                  <label class="check">
                    <input type="checkbox" bind:checked={ownSounds} />
                    {t('view.own_sounds')}
                  </label>
                  <HelpTip {t} topic={t('view.own_sounds')} text={t('view.own_sounds_hint')} />
                </div>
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
                      <tr>
                        <th scope="row">{t('view.tone.start_lights')}</th>
                        <td></td>
                        <td>
                          <input
                            type="checkbox"
                            aria-label={`${t('view.tone.start_lights')}: ${t('view.say.tone')}`}
                            checked={tones.includes('start_lights')}
                            onchange={() => (tones = toggleTone(tones, 'start_lights'))}
                          />
                        </td>
                      </tr>
                      {#each sayKinds as kind (kind)}
                        {@const label = t(`view.say.${kind}`)}
                        <tr>
                          <th scope="row">{label}</th>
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
            {@render addressNote()}
            <div class="actions">
              <button onclick={copy} disabled={empty}>
                {copied ? t('view.copied') : t('view.copy')}
              </button>
              {#if empty}
                <button class="primary" disabled>{t('view.open')}</button>
              {:else}
                <a class="button primary" href={address}>{t('view.open')}</a>
              {/if}
            </div>
            {#if !empty}
              <button
                type="button"
                class="qr-button"
                title={t('view.qr_enlarge')}
                onclick={() => (enlarged = { link, name: null })}
              >
                <img
                  class="qr"
                  src={qrUrl(link)}
                  alt={t('view.qr_alt', { link })}
                  width="280"
                  height="280"
                />
              </button>
            {/if}
          </div>

          <fieldset>
            <legend>{t('view.presets')}<HelpTip {t} text={t('view.presets_hint')} /></legend>
            {#if !mayManage}
              <p class="hint">
                {t('view.presets_login')}
                <a href="/">{t('auth.back')}</a>
              </p>
            {:else}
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
                    <button
                      onclick={() => savePreset(true)}
                      disabled={empty || presetName.trim() === ''}
                    >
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
              {@const shown = presetLink}
              {@const name = current.name}
              <div class="link">
                <label>
                  <span>{t('view.preset_link', { name })}</span>
                  <input readonly value={shown} onfocus={(event) => event.currentTarget.select()} />
                </label>
                <button
                  type="button"
                  class="qr-button"
                  title={t('view.qr_enlarge')}
                  onclick={() => (enlarged = { link: shown, name })}
                >
                  <img
                    class="qr"
                    src={qrUrl(shown)}
                    alt={t('view.qr_alt', { link: shown })}
                    width="280"
                    height="280"
                  />
                </button>
              </div>
            {/if}
          </fieldset>
        {/if}
      </div>
    </Tabs>
  {/if}

  {#if enlarged}
    <QrDialog
      link={enlarged.link}
      name={enlarged.name}
      alt={t('view.qr_alt', { link: enlarged.link })}
      closeLabel={t('action.close')}
      onclose={() => (enlarged = null)}
    />
  {/if}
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

  .selects select {
    min-width: 220px;
  }

  .link {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .link label {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .link input {
    width: 100%;
    box-sizing: border-box;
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

  .tab-body {
    display: flex;
    flex-direction: column;
    gap: 20px;
    padding-top: 16px;
  }

  .qr-button {
    align-self: flex-start;
    padding: 0;
    border: none;
    background: none;
    cursor: zoom-in;
    line-height: 0;
  }

  .qr {
    max-width: 100%;
    height: auto;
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

  .saved {
    color: var(--running-fg);
  }
</style>
