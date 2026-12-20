<script lang="ts">
  // The theme editor of the extensions page: a new theme, a copy of any
  // theme (the standard gives an empty one) or one's own theme to change.
  // Its name above four tabs, the colours in light and in dark, the fonts
  // and the images, each a form made from a description
  // (DescribedForm.svelte) with the standard's values as placeholders and
  // a button back to the standard; colours with little contrast are
  // warned of (lib/contrast.ts). Beside it a preview (PreviewFrame.svelte)
  // shows the draft before it is saved, its new files at `blob:` addresses
  // this editor makes and releases once it closes. Saving makes the theme
  // first (new or copy), then puts its files, then its values; a refusal
  // shows at its field. Leaving with changes asks first (EditorPanel). The
  // logic is in lib/themeEditor.ts.
  import { onDestroy, tick } from 'svelte';
  import DescribedForm from './DescribedForm.svelte';
  import EditorPanel from './EditorPanel.svelte';
  import PreviewFrame from './PreviewFrame.svelte';
  import Tabs from './Tabs.svelte';
  import { ApiError, type Api, type PackageTarget, type PreviewScene, type Theme } from './lib/api';
  import { choosePackage, type PackageOption } from './lib/packageChoice';
  import { contrastWarnings } from './lib/contrast';
  import { areas, type Area } from './lib/designValues';
  import { EditorForm } from './lib/editorForm.svelte';
  import { reasonOnlyText, themeName } from './lib/extensions';
  import {
    formProblems,
    type DescribedField,
    type FileValue,
    type FormValues,
  } from './lib/form/described';
  import { formatNumber } from './lib/format';
  import { labelText, type MessageKey, type Params } from './lib/i18n';
  import { limitParams } from './lib/limits';
  import type { Editor } from './lib/menu';
  import { sampleScenes, type PreviewTarget } from './lib/preview';
  import type { ColorScheme } from './lib/theme';
  import {
    MAX_NAME,
    baseValuesOf,
    copyName,
    draftFrom,
    draftProblems,
    draftTheme,
    draftUrls,
    editorDescriptions,
    editorTabs,
    refusalPlace,
    saveTheme,
    trackLogoDraft,
    trackLogoOffer,
    type EditorTab,
    type FieldPlace,
    type SaveTarget,
    type ThemeDraft,
  } from './lib/themeEditor';
  import { replayEntries, type ViewId } from './lib/views/directory';
  import ImageIcon from '@lucide/svelte/icons/image';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: string;
    /** What the address names: a new theme, or one to edit or copy. */
    editor: Editor;
    /** The active track profile, whose logo the theme may take. */
    track: { id: string; logo: string | null } | null;
    /** Runs a change, then loads the page's lists again; true if it
     * worked. A refusal shows above the page. */
    change: (work: () => Promise<unknown>) => Promise<boolean>;
    /** The text of a refusal. */
    failed: (problem: unknown) => string;
    /** Shows what keeps the theme from being edited or saved, above the
     * page. */
    onerror: (text: string) => void;
    /** Says what saving did, above the page. */
    notify: (text: string) => void;
    /** Back to the list. */
    onback: () => void;
    /** The packages made here, which a new one can go into. */
    packages: PackageOption[];
  }

  let {
    api,
    t,
    language,
    editor,
    track,
    change,
    failed,
    onerror,
    notify,
    onback,
    packages,
  }: Props = $props();

  const descriptions = editorDescriptions();

  /** The theme the draft started from; `null` for a new one. */
  let source = $state.raw<Theme | null>(null);
  let loaded = $state(false);
  let draft = $state<ThemeDraft>(draftFrom(null, ''));
  let target: SaveTarget = { editing: null, copyOf: null };
  let tab = $state<EditorTab>('light');
  /** Save was tried: every problem shows. */
  let tried = $state(false);
  /** A refusal of the service at its field, while the field holds what
   * was refused. */
  let refused = $state<(FieldPlace & { text: string; value: string }) | null>(null);
  let trackLogoError = $state<string | null>(null);
  let editorElement = $state<HTMLElement | null>(null);

  const form = new EditorForm(() => draft);

  // Fills the form once for the editor the address names.
  $effect(() => {
    const shown = editor;
    let current = true;
    void fill(shown, () => current);
    return () => {
      current = false;
    };
  });

  async function fill(shown: Editor, current: () => boolean) {
    loaded = false;
    if (shown.kind === 'new') {
      source = null;
      draft = draftFrom(null, '');
      target = { editing: null, copyOf: null };
    } else {
      let theme: Theme;
      try {
        theme = await api.theme(shown.id);
      } catch (problem) {
        if (!current()) return;
        onerror(failed(problem));
        onback();
        return;
      }
      if (!current()) return;
      if (shown.kind === 'edit' && theme.builtin) {
        onerror(failed(new ApiError('builtin_theme')));
        onback();
        return;
      }
      source = theme;
      const copy = shown.kind === 'copy';
      draft = draftFrom(theme, copy ? copyName(t, themeName(theme, t)) : theme.name);
      target = copy ? { editing: null, copyOf: theme.id } : { editing: theme.id, copyOf: null };
    }
    tab = 'light';
    tried = false;
    refused = null;
    loaded = true;
    void form.filled();
  }

  const title = $derived(
    editor.kind === 'new'
      ? t('themes.editor.new_title')
      : source === null
        ? t('themes.editor.loading')
        : t(editor.kind === 'copy' ? 'themes.editor.copy_title' : 'themes.editor.edit_title', {
            name: themeName(source, t),
          }),
  );

  // The files chosen are this editor's: released once it closes.
  const owned = new Set<string>();
  $effect(() => {
    for (const url of draftUrls(draft)) owned.add(url);
  });
  onDestroy(() => {
    for (const url of owned) URL.revokeObjectURL(url);
  });

  // What keeps it from being saved: the forms' own checks, the rules of
  // a theme and the name.
  const problems = $derived(draftProblems(draft));
  const formFails = $derived(
    Object.fromEntries(
      editorTabs.map((each) => [
        each,
        Object.keys(formProblems(descriptions[each], draft[each])).length > 0,
      ]),
    ) as Record<EditorTab, boolean>,
  );
  const nameProblem = $derived(
    !tried
      ? null
      : draft.name.trim() === ''
        ? t('form.problem.required')
        : [...draft.name.trim()].length > MAX_NAME
          ? t('form.problem.too_long', { max: MAX_NAME })
          : null,
  );

  /** The problems shown at the fields of `each` besides their own:
   * a refusal of the service, and after Save the rules of a theme. */
  function errorsOf(each: EditorTab): Record<string, string> {
    const errors: Record<string, string> = {};
    if (tried) {
      const own = formProblems(descriptions[each], draft[each]);
      for (const problem of problems) {
        if (problem.tab !== each || problem.key in own) continue;
        errors[problem.key] = reasonOnlyText(t, problem.reason) ?? '';
      }
    }
    if (refused?.tab === each && JSON.stringify(draft[each][refused.key]) === refused.value) {
      errors[refused.key] = refused.text;
    }
    return errors;
  }

  const nameError = $derived(
    refused?.tab === null && JSON.stringify(draft.name) === refused.value
      ? refused.text
      : nameProblem,
  );

  async function save(): Promise<boolean> {
    tried = true;
    refused = null;
    const failing = editorTabs.find(
      (each) => formFails[each] || problems.some((problem) => problem.tab === each),
    );
    if (failing !== undefined || problems.some((problem) => problem.tab === null)) {
      if (failing !== undefined) tab = failing;
      onerror(t('themes.editor.problems'));
      void showProblem();
      return false;
    }
    // A new one goes where the administrator says, asked each time it is
    // made (a refusal leaves it new).
    let where: PackageTarget | undefined;
    if (target.editing === null) {
      const chosen = await choosePackage(t, draft.name.trim(), packages);
      if (chosen === null) return false;
      where = chosen;
    }
    const answer: { theme?: Theme } = {};
    const saved = await change(async () => {
      try {
        answer.theme = await saveTheme(api, { ...target, package: where }, draft, (id) => {
          // Made now: saving again changes it.
          target = { editing: id, copyOf: null };
        });
      } catch (problem) {
        const place = refusalPlace(problem, t);
        if (place !== null) {
          const value = place.tab === null ? draft.name : draft[place.tab][place.key];
          refused = { ...place, value: JSON.stringify(value) };
          if (place.tab !== null) tab = place.tab;
        }
        throw problem;
      }
    });
    if (!saved) void showProblem();
    if (saved && answer.theme) notify(t('themes.editor.saved', { name: answer.theme.name }));
    return saved;
  }

  /** Scrolls to the first field with a problem, once it shows. */
  async function showProblem() {
    await tick();
    const field = editorElement?.querySelector('[aria-invalid="true"], [role="alert"]');
    field?.scrollIntoView({ block: 'center' });
  }

  function reset(each: EditorTab) {
    draft[each] = baseValuesOf(each, draft[each]);
  }

  // The track logo as the theme's logo.
  const trackLogo = $derived(trackLogoOffer(track));

  async function takeTrackLogo(key: string) {
    if (trackLogo === null) return;
    trackLogoError = null;
    try {
      draft.images[key] = await trackLogoDraft(trackLogo, draft.images[key] as FileValue);
    } catch {
      trackLogoError = t('themes.editor.track_logo_failed');
    }
  }

  // The preview: the draft in the area, view (one with lanes) and scene
  // chosen, in the colour scheme of the tab shown.
  let area = $state<Area>('display');
  let view = $state<ViewId>(replayEntries()[0].id);
  let scene = $state<string>('racing');
  let scenes = $state<PreviewScene[]>([]);
  let mode = $state<ColorScheme>('light');
  $effect(() => {
    api.previewSample().then(
      (sample) => (scenes = sampleScenes(sample)),
      () => (scene = 'live'),
    );
  });
  $effect(() => {
    if (tab === 'light' || tab === 'dark') mode = tab;
  });
  const previewTarget = $derived<PreviewTarget>(
    area === 'display'
      ? { area, view, scene: scenes.find((each) => each.scene === scene) ?? null }
      : { area },
  );
  const shown = $derived(draftTheme(draft, source));

  /** The warnings of little contrast in a colour scheme. */
  function contrastOf(scheme: ColorScheme): string[] {
    const colors: Record<string, string> = {};
    for (const [name, value] of Object.entries(draft[scheme] as FormValues)) {
      if (typeof value === 'string') colors[name] = value;
    }
    const label = (name: string) => t(`themes.editor.value.${name}` as MessageKey);
    return contrastWarnings(colors, scheme).map((warning) =>
      t('themes.editor.contrast', {
        foreground: label(warning.foreground),
        background: label(warning.background),
        ratio: formatNumber(warning.ratio, language, 1),
      }),
    );
  }
</script>

{#snippet extra(field: DescribedField)}
  {#if field.key.startsWith('logo-') && trackLogo !== null}
    <div>
      <button type="button" onclick={() => void takeTrackLogo(field.key)}>
        <ImageIcon />{t('themes.editor.track_logo')}
      </button>
    </div>
    {#if trackLogoError}<p class="error" role="alert">{trackLogoError}</p>{/if}
  {/if}
{/snippet}

<EditorPanel {t} {title} {form} onsave={save} {onback} saveDisabled={!loaded} wide novalidate>
  {#if !loaded}
    <p class="hint">{t('themes.editor.loading')}</p>
  {:else}
    <div class="theme-editor" bind:this={editorElement}>
      <div class="theme-form">
        <p class="hint">{t('themes.editor.hint')}</p>
        <label>
          <span>{t('themes.editor.name')}</span>
          <input
            bind:value={draft.name}
            autocomplete="off"
            maxlength={MAX_NAME}
            aria-invalid={nameError !== null || undefined}
            aria-describedby={nameError ? 'theme-name-problem' : undefined}
          />
          {#if nameError}
            <span class="error" id="theme-name-problem" role="alert">{nameError}</span>
          {/if}
        </label>
        <Tabs
          tabs={editorTabs.map((id) => ({ id, label: t(`themes.editor.tab.${id}`) }))}
          bind:selected={tab}
          label={t('themes.editor.tabs')}
          id="theme-editor"
        >
          <div class="tab-body">
            {#if tab === 'light' || tab === 'dark'}
              {@const warnings = contrastOf(tab)}
              {#if warnings.length > 0}
                <ul class="warning" role="status">
                  {#each warnings as warning (warning)}<li>{warning}</li>{/each}
                </ul>
              {/if}
            {:else if tab === 'fonts'}
              <p class="hint">{t('themes.editor.fonts_hint', limitParams)}</p>
            {/if}
            {#key tab}
              <DescribedForm
                {t}
                {language}
                description={descriptions[tab]}
                bind:values={draft[tab]}
                showProblems={tried}
                errors={errorsOf(tab)}
                {extra}
              />
            {/key}
            <div class="reset">
              <button type="button" onclick={() => reset(tab)}>
                <RotateCcw />{t('themes.editor.reset')}
              </button>
              <span class="hint">{t(`themes.editor.reset_hint.${tab}`)}</span>
            </div>
          </div>
        </Tabs>
      </div>

      <section class="theme-preview" aria-labelledby="theme-editor-preview">
        <h3 id="theme-editor-preview" class="subhead">{t('preview.title')}</h3>
        <div class="fields preview-choice">
          <label>
            <span>{t('themes.editor.preview_area')}</span>
            <select bind:value={area}>
              {#each areas as each (each)}
                <option value={each}>{t(`themes.area.${each}`)}</option>
              {/each}
            </select>
          </label>
          {#if area === 'display'}
            <label>
              <span>{t('preview.design')}</span>
              <select bind:value={view}>
                {#each replayEntries() as each (each.id)}
                  <option value={each.id}>{labelText(each.names.title, t, language)}</option>
                {/each}
              </select>
            </label>
            <label>
              <span>{t('preview.scene')}</span>
              <select bind:value={scene}>
                {#each scenes as each (each.scene)}
                  <option value={each.scene}>{t(`preview.scene.${each.scene}`)}</option>
                {/each}
                <option value="live">{t('preview.scene.live')}</option>
              </select>
            </label>
          {/if}
          <label>
            <span>{t('view.mode')}</span>
            <select bind:value={mode}>
              <option value="light">{t('settings.theme.light')}</option>
              <option value="dark">{t('settings.theme.dark')}</option>
            </select>
          </label>
        </div>
        <PreviewFrame
          target={previewTarget}
          {mode}
          theme={shown}
          title={t('preview.frame', { area: t(`themes.area.${area}`) })}
          height={area === 'display' ? 420 : 560}
        />
      </section>
    </div>
  {/if}
</EditorPanel>

<style>
  .theme-editor {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 24px;
    align-items: start;
  }

  @media (min-width: 1200px) {
    .theme-editor {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    }

    .theme-preview {
      position: sticky;
      top: 16px;
    }
  }

  .theme-form,
  .theme-preview,
  .tab-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  .tab-body {
    padding-top: 12px;
  }

  /* The colours of a group side by side where there is room, so that a
     colour scheme's many values do not make one long column. */
  .tab-body :global(.described-form fieldset) {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 12px 16px;
  }

  .tab-body :global(.described-form fieldset > p.hint) {
    grid-column: 1 / -1;
  }

  .theme-preview .subhead {
    margin: 0;
  }

  .preview-choice {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 12px;
  }

  .reset {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
  }

  label .error,
  p.error {
    margin: 0;
    font-weight: normal;
  }
</style>
