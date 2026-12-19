<script lang="ts">
  // The page that sets up race views, a page of the app (`/view`). Two
  // tabs: the presets, listed for everyone to open or show
  // as a QR code (race control also edits, renames and deletes them, and
  // chooses which the side menu lists under the displays), and
  // setting up a view in numbered sections: the view from tiles, the
  // lanes, the display options, the view's own settings and the sound
  // (DesignTiles.svelte, DescribedForm.svelte, SoundSettings.svelte), each
  // section and option only as far as the view's entry in the directory
  // has it. Beside them, in view while they scroll, the actions
  // (ChooserActions.svelte): open the view, its link and QR code, save it
  // as a preset. The link, or a preset saved in the
  // service, opens the view on any display without a login; QR codes show
  // large in an overlay when clicked. Besides its colour scheme a view may have a theme
  // of its own: the one set for the display (none of its own), the
  // standard, a built-in or an own one; one that is missing or has a
  // problem is kept, with a warning. Links and QR codes carry the address displays
  // reach the service at where the page's own would not do (`linkBase`).
  // A preset loaded that names a view of a package the page does not have
  // yet keeps its view and own settings as they are (pending), says that it
  // waits, and shows that view, or else the first, once they are there.
  import DescribedForm from '../DescribedForm.svelte';
  import HelpTip from '../HelpTip.svelte';
  import { confirmDelete } from '../lib/confirm';
  import QrDialog from '../QrDialog.svelte';
  import ChooserActions from './ChooserActions.svelte';
  import DesignTiles from './DesignTiles.svelte';
  import PresetNameDialog from './PresetNameDialog.svelte';
  import SoundSettings from './SoundSettings.svelte';
  import Tabs from '../Tabs.svelte';
  import {
    chooserTabs,
    initialTab,
    themeChoices,
    viewSummary,
    type ChooserTab,
  } from '../lib/views/chooser';
  import { appearance, STANDARD_THEME } from '../lib/appearance/state.svelte';
  import { themeName as nameOfTheme } from '../lib/extensions';
  import { linkBase } from '../lib/displayAddress';
  import { noticeOf } from '../lib/notice';
  import { pageUrl, type Page } from '../lib/menu';
  import { menuPresets } from '../lib/menuPresets.svelte';
  import { can, roleOf } from '../lib/permissions';
  import { untrack } from 'svelte';
  import {
    type Api,
    apiErrorText,
    type DisplayAddress,
    type Me,
    type Preset,
    type ThemeSummary,
    voicesFor,
    type Voice,
  } from '../lib/api';
  import { browserSynth, speechHint } from '../lib/speech';
  import { labelText, languages, type Language, type Translate } from '../lib/i18n';
  import { laneLabel } from '../lib/lanes';
  import type { Lane, SpeechOutput } from '../lib/protocol';
  import type { ColorScheme } from '../lib/theme';
  import {
    MAX_LANES,
    presetUrl,
    presetSettings,
    resolvePending,
    showsTrackLogo,
    toggleLane,
    viewFromPreset,
    viewUrl,
    type ViewDraft,
    type ViewSettings,
  } from '../lib/views/route';
  import type { SayKind } from '../lib/views/say';
  import { defaultView, viewEntry, type ViewId } from '../lib/views/directory';
  import { viewPackages } from '../lib/views/packages.svelte';
  import { formOptions, hasOwnSettings, viewOptions } from '../lib/views/options';
  import type { FormValues } from '../lib/form/described';
  import { defaultGhostSource, ghostModes, type GhostSource } from '../lib/views/ghost';
  import type { ToneKind } from '../lib/views/signals';
  import { speedModes, type SpeedMode } from '../lib/views/speed';

  let {
    api,
    t,
    language: uiLanguage,
    me,
    trackLanes,
    speechOutput,
    initial,
    onpage,
  }: {
    api: Api;
    t: Translate;
    /** The language of the page itself. */
    language: Language;
    /** The login of this browser; `null` until known. */
    me: Me | null;
    /** The lanes of the chosen track; empty without a connection. */
    trackLanes: Lane[];
    /** How the service speaks; `null` until known. */
    speechOutput: SpeechOutput | null;
    /** What the link that opened the page chose already. */
    initial: ViewDraft;
    /** Opens another page of the app in place. */
    onpage: (page: Page) => void;
  } = $props();

  /** Without a connection, offer every lane a track can have. */
  const laneCount = $derived(trackLanes.length || MAX_LANES);

  // The link may bring a choice to start from; the page does not follow
  // later changes of it.
  const start = untrack(() => $state.snapshot(initial));
  let lanes = $state<number[] | null>(start.lanes);
  let design = $state<ViewId>(start.design ?? defaultView().id);
  /** Whether `design` names a view of a package not known yet: it and the
   * own settings are kept as they are until the views of packages are
   * there. */
  let pending = $state(start.pending);
  let mode = $state<ColorScheme | null>(start.mode);
  let theme = $state<string | null>(start.theme);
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
  let ghostOn = $state(start.ghost !== 'off');
  let ghostSource = $state<GhostSource>(start.ghost === 'off' ? defaultGhostSource : start.ghost);
  const ghostSources = ghostModes.filter((mode): mode is GhostSource => mode !== 'off');
  /** The entry of the view chosen, which says what it has. */
  const entry = $derived(viewEntry(design) ?? defaultView());
  /** The view's own settings as the link or preset gave them, with what
   * the form held for the views chosen before; kept for any view. */
  let options = $state<Record<string, string>>(start.options);
  /** The form of the chosen view's own settings, made anew for each view
   * and each preset loaded. */
  let optionForm = $state<FormValues>(untrack(() => viewOptions(entry.settings, options)));
  const ownSettings = $derived(hasOwnSettings(entry.settings));

  /** Chooses view `next`, keeping what the form held for the one before. */
  function chooseDesign(next: ViewId) {
    options = formOptions(entry.settings, optionForm, options);
    design = next;
    pending = false;
    optionForm = viewOptions(entry.settings, options);
  }

  const settings: ViewSettings = $derived({
    design,
    lanes,
    mode,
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
    ghost: ghostOn ? ghostSource : 'off',
    options: formOptions(entry.settings, optionForm, options),
    pending,
  });
  const sectionLabels = {
    design: 'view.design',
    lanes: 'view.lanes',
    display: 'view.display',
    options: 'view.own_settings',
    sound: 'view.sound',
  } as const;
  type Section = keyof typeof sectionLabels;
  /** The sections of the setup, numbered as shown: lanes and sound only
   * for views with lanes, the view's own settings only where it has any. */
  const sections: readonly Section[] = $derived([
    'design',
    ...(entry.lanes ? (['lanes'] as const) : []),
    'display',
    ...(ownSettings ? (['options'] as const) : []),
    ...(entry.lanes ? (['sound'] as const) : []),
  ]);
  const legendOf = (section: Section) =>
    `${sections.indexOf(section) + 1} · ${t(sectionLabels[section])}`;
  const chosen = (lane: number) => lanes === null || lanes.includes(lane);
  const address = $derived(viewUrl(settings));

  /** Where displays reach the service; `null` until known. */
  let display = $state<DisplayAddress | null>(null);
  $effect(() => {
    api.displayAddress().then(
      (answer) => (display = answer),
      () => (display = null),
    );
  });
  /** Where links and QR codes point: the page itself opens them here. */
  const base = $derived(linkBase(window.location, display));
  const origin = $derived(base.origin);
  const link = $derived(`${origin}${address}`);
  const empty = $derived(lanes !== null && lanes.length === 0);

  /** The themes to choose from; `null` while loading or when they could
   * not be loaded. */
  let themes = $state<ThemeSummary[] | null>(null);
  $effect(() => {
    api.themes().then(
      (list) => (themes = list),
      () => (themes = null),
    );
  });
  const choices = $derived(themeChoices(themes, theme));
  /** The name of the theme set for the display. */
  const installedTheme = $derived(
    appearance.themes.display === null
      ? t('view.display_theme.standard')
      : nameOfTheme(appearance.themes.display, t),
  );
  /** The name of the view's own theme, if it has one and it is known. */
  const themeName = $derived.by(() => {
    if (theme === STANDARD_THEME) return t('view.display_theme.standard');
    const known = themes?.find((item) => item.id === theme);
    return known === undefined ? null : nameOfTheme(known, t);
  });

  /** The voices of the service; `null` while loading. */
  let voices = $state<Voice[] | null>(null);
  $effect(() => {
    api.voices().then(
      (list) => (voices = list),
      () => (voices = []),
    );
  });

  /** What to say about the speech of the view, in the language it speaks. */
  const voiceHint = $derived(
    speechHint(
      speechOutput ?? 'auto',
      voices === null ? null : voicesFor(voices, language ?? uiLanguage).length > 0,
      browserSynth() !== null,
    ),
  );

  // Presets: anyone lists and opens them; race control and administrators
  // save, change and delete them.
  let presets = $state<Preset[]>([]);
  /** The tab shown; `null` until the presets have been loaded once. */
  let tab = $state<ChooserTab | null>(null);
  /** What the QR overlay shows, if it is open. */
  let enlarged = $state<{ link: string; name: string | null } | null>(null);
  /** The preset loaded or saved last: the action bar updates it. */
  let current = $state<Preset | null>(null);
  let presetError = $state<string | null>(null);
  /** What the bar says the last save did (presetError comes first). */
  let presetSaved = $state<string | null>(null);
  const presetNotice = $derived(noticeOf(presetError, presetSaved));
  /** The preset being renamed, if any. */
  let renaming = $state<Preset | null>(null);
  const mayManage = $derived(can(roleOf(me), 'manage_presets'));
  const presetLink = $derived(current ? `${origin}${presetUrl(current.slug)}` : null);
  const linkOf = (preset: Preset) => `${origin}${presetUrl(preset.slug)}`;

  refreshPresets().then((loaded) => (tab = initialTab(loaded ? presets : null)));

  /** Loads the presets again, for the menu too; false if that failed. */
  async function refreshPresets(): Promise<boolean> {
    try {
      presets = await api.presets();
      menuPresets.put(presets);
      return true;
    } catch (error) {
      presetError = apiErrorText(error, t);
      return false;
    }
  }

  function loadPreset(preset: Preset) {
    const read = viewFromPreset(preset.settings);
    const loaded = viewPackages.loaded ? resolvePending(read, 'first') : read;
    lanes = loaded.lanes;
    design = loaded.design;
    pending = loaded.pending;
    mode = loaded.mode;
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
    ghostOn = loaded.ghost !== 'off';
    if (loaded.ghost !== 'off') ghostSource = loaded.ghost;
    options = loaded.options;
    optionForm = viewOptions(entry.settings, options);
    current = preset;
    presetError = null;
    presetSaved = null;
  }

  // A view pending is decided once the views of packages are there: its
  // own, if known, else the first view; its own settings stay.
  $effect(() => {
    if (!pending || !viewPackages.loaded) return;
    untrack(() => {
      design = resolvePending($state.snapshot(settings), 'first').design;
      pending = false;
      optionForm = viewOptions(entry.settings, options);
    });
  });

  /** Loads `preset` into the setup tab, to change and save it again. */
  function editPreset(preset: Preset) {
    loadPreset(preset);
    tab = 'setup';
  }

  /** Saved `preset`: it becomes the one the bar updates, said briefly. */
  async function presetStored(preset: Preset) {
    current = preset;
    presetError = null;
    presetSaved = null;
    presetSaved = t('view.preset_saved', { name: preset.name });
    await refreshPresets();
  }

  /** Saves the settings as a new preset named `name`; the error's text if
   * that failed, for the dialog that asked the name. */
  async function createPreset(name: string): Promise<string | null> {
    try {
      await presetStored(await api.createPreset(name, presetSettings(settings)));
      return null;
    } catch (error) {
      return apiErrorText(error, t);
    }
  }

  /** Saves the settings into the preset loaded or saved last. */
  async function updatePreset() {
    if (current === null) return;
    try {
      await presetStored(
        await api.updatePreset(current.slug, current.name, presetSettings(settings)),
      );
    } catch (error) {
      presetError = apiErrorText(error, t);
    }
  }

  /** Gives `preset` the name `name`, its settings as they are. */
  async function renamePreset(preset: Preset, name: string): Promise<string | null> {
    try {
      const renamed = await api.updatePreset(preset.slug, name, preset.settings);
      if (current?.slug === renamed.slug) current = renamed;
      await refreshPresets();
      return null;
    } catch (error) {
      return apiErrorText(error, t);
    }
  }

  /** Lists `preset` in the side menu under the displays, or not. */
  async function showInMenu(preset: Preset, inMenu: boolean) {
    presetError = null;
    try {
      const changed = await api.updatePreset(preset.slug, preset.name, preset.settings, inMenu);
      if (current?.slug === changed.slug) current = changed;
    } catch (error) {
      presetError = apiErrorText(error, t);
    }
    // Also after a failure: the box shows what the service has.
    await refreshPresets();
  }

  async function deletePreset(preset: Preset) {
    const consequence = t('view.preset_delete_consequence');
    if (!(await confirmDelete(t, preset.name, consequence))) return;
    presetError = null;
    try {
      await api.deletePreset(preset.slug);
      if (current?.slug === preset.slug) current = null;
      await refreshPresets();
    } catch (error) {
      presetError = apiErrorText(error, t);
    }
  }

  const summary = $derived(
    viewSummary(settings, themeName)
      .map((part) => t(part.key, part.params))
      .join(' · '),
  );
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

<section class="chooser">
  <h2>{t('view.chooser_title')}<HelpTip {t} text={t('view.chooser_hint')} /></h2>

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
            <p class="muted">{t('view.presets_none')}</p>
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
                    <label class="check">
                      <input
                        type="checkbox"
                        checked={preset.in_menu}
                        onchange={(event) => showInMenu(preset, event.currentTarget.checked)}
                      />
                      {t('view.preset_in_menu')}
                    </label>
                    <button onclick={() => editPreset(preset)}>{t('view.preset_edit')}</button>
                    <button onclick={() => (renaming = preset)}>{t('view.preset_rename')}</button>
                    <button onclick={() => deletePreset(preset)}>{t('view.preset_delete')}</button>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
          {#if presetError}
            <p class="error" role="alert">{presetError}</p>
          {/if}
        {:else}
          <div class="setup-frame">
            <div class="setup">
              <div class="sections">
                <DesignTiles
                  {t}
                  language={uiLanguage}
                  legend={legendOf('design')}
                  bind:design={() => design, chooseDesign}
                />
                {#if pending}
                  <p class="hint" role="status">{t('view_packages.waiting')}</p>
                {/if}
                {#if entry.hint !== null}
                  <p class="hint">{t(entry.hint)}</p>
                {/if}

                {#if entry.lanes}
                  <fieldset>
                    <legend>{legendOf('lanes')}</legend>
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
                  <legend>{legendOf('display')}</legend>
                  <div class="selects">
                    <label>
                      <span>{t('view.mode')}</span>
                      <select bind:value={mode}>
                        <option value={null}>{t('view.mode.auto')}</option>
                        <option value="light">{t('settings.theme.light')}</option>
                        <option value="dark">{t('settings.theme.dark')}</option>
                      </select>
                    </label>
                    <label>
                      <span>{t('view.display_theme')}</span>
                      <select bind:value={theme}>
                        <option value={null}>
                          {t('view.display_theme.installed', { name: installedTheme })}
                        </option>
                        <option value={STANDARD_THEME}>{t('view.display_theme.standard')}</option>
                        {#if choices.builtin.length > 0}
                          <optgroup label={t('view.display_theme.builtin')}>
                            {#each choices.builtin as item (item.id)}
                              <option value={item.id}>{nameOfTheme(item, t)}</option>
                            {/each}
                          </optgroup>
                        {/if}
                        {#if choices.own.length > 0}
                          <optgroup label={t('view.display_theme.own')}>
                            {#each choices.own as item (item.id)}
                              <option value={item.id}>{nameOfTheme(item, t)}</option>
                            {/each}
                          </optgroup>
                        {/if}
                        {#if choices.other !== null}
                          <option value={choices.other}>
                            {choices.missing
                              ? t('view.display_theme.missing', { id: choices.other })
                              : choices.other}
                          </option>
                        {/if}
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
                    {#if entry.lanes}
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
                  {#if choices.missing}
                    <p class="warning" role="status">
                      {t('view.display_theme.warning', { id: choices.other ?? '' })}
                    </p>
                  {/if}

                  <div class="checks">
                    {#if entry.lanes}
                      <label class="check">
                        <input type="checkbox" bind:checked={winner} />
                        {t('view.winner_screen')}
                      </label>
                      <label class="check">
                        <input type="checkbox" bind:checked={startLights} />
                        {t('view.start_lights')}
                      </label>
                    {/if}
                    {#if entry.slideshow}
                      <label class="check">
                        <input type="checkbox" bind:checked={slideshow} />
                        {t('view.slideshow')}
                      </label>
                    {/if}
                    {#if entry.rain}
                      <label class="check">
                        <input type="checkbox" bind:checked={rain} />
                        {t('view.rain')}
                      </label>
                    {/if}
                    {#if entry.ghost}
                      <div class="ghost">
                        <div class="with-help">
                          <label class="check">
                            <input type="checkbox" bind:checked={ghostOn} />
                            {t('view.ghost')}
                          </label>
                          <HelpTip {t} topic={t('view.ghost')} text={t('view.ghost.hint')} />
                        </div>
                        {#if ghostOn}
                          <select bind:value={ghostSource} aria-label={t('view.ghost.against')}>
                            {#each ghostSources as source (source)}
                              <option value={source}>{t(`view.ghost.${source}`)}</option>
                            {/each}
                          </select>
                        {/if}
                      </div>
                    {/if}
                    {#if showsTrackLogo(design, winner && entry.lanes)}
                      <label class="check">
                        <input type="checkbox" bind:checked={trackLogo} />
                        {t('view.track_logo')}
                      </label>
                    {/if}
                  </div>
                </fieldset>

                {#if ownSettings}
                  <fieldset>
                    <legend>{legendOf('options')}</legend>
                    {#key entry.id}
                      <DescribedForm
                        {t}
                        language={uiLanguage}
                        description={entry.settings}
                        bind:values={optionForm}
                      />
                    {/key}
                  </fieldset>
                {/if}

                {#if entry.lanes}
                  <SoundSettings
                    {t}
                    legend={legendOf('sound')}
                    bind:sound
                    bind:ownSounds
                    bind:say
                    bind:tones
                    voiceHint={voiceHint === null ? null : t(`view.voice.${voiceHint}`)}
                  />
                {/if}
                <div class="address-below">{@render addressNote()}</div>
              </div>
              <ChooserActions
                {t}
                title={labelText(entry.names.title, t, uiLanguage)}
                {summary}
                {address}
                {link}
                {empty}
                {addressNote}
                onenlarge={(shown, name) => (enlarged = { link: shown, name })}
                {mayManage}
                {current}
                {presetLink}
                notice={presetNotice}
                oncreate={createPreset}
                onupdate={updatePreset}
                onlogin={() => onpage('login')}
              />
            </div>
          </div>
        {/if}
      </div>
    </Tabs>
  {/if}

  {#if renaming}
    {@const preset = renaming}
    <PresetNameDialog
      {t}
      title={t('view.preset_rename_title')}
      name={preset.name}
      onsave={(name) => renamePreset(preset, name)}
      onclose={() => (renaming = null)}
    />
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
</section>

<style>
  .chooser {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  /* The settings and, in view beside them or below them on narrow screens,
     the actions (ChooserActions.svelte). Flex, not grid: a sticky item
     stays within its containing block, a grid item's being its own area. */
  .setup-frame {
    container: chooser / inline-size;
  }

  .setup {
    display: flex;
    align-items: flex-start;
    gap: 20px;
  }

  .sections {
    flex: 1 1 auto;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .address-below {
    display: none;
  }

  .address-below :global(p) {
    margin: 0;
  }

  @container chooser (max-width: 720px) {
    .setup {
      flex-direction: column;
      align-items: stretch;
    }

    .address-below {
      display: block;
    }
  }

  h2 {
    margin: 0;
  }

  .lanes {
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
    gap: 12px 20px;
    flex-wrap: wrap;
  }

  .selects label {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .selects select {
    min-width: 200px;
  }

  .checks {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 10px 20px;
  }

  .ghost {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
  }

  .tab-body {
    display: flex;
    flex-direction: column;
    gap: 20px;
    padding-top: 16px;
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
</style>
