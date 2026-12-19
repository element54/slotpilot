<script lang="ts">
  // The themes tab of the extensions page: the theme of each area (the
  // standard, built-in themes and own ones without a problem), with a
  // warning where the chosen one does not apply, and the list of themes
  // with their problems, export, a race view showing one, and deleting own
  // ones, with buttons to make a theme, to copy any theme without a
  // problem and to edit one's own (ThemeEditor.svelte, opened by the
  // address). Between them a preview per area shows the theme chosen in the
  // form before it is saved: the display on a race view at a scene of the
  // sample race or live, the interface on its sample page
  // (PreviewFrame.svelte, lib/preview.ts). The logic is in
  // lib/extensions.ts.
  import DataTable from './DataTable.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import IconButton from './IconButton.svelte';
  import PreviewFrame from './PreviewFrame.svelte';
  import SettingsForm from './SettingsForm.svelte';
  import type { Api, Appearance, PreviewScene, Theme, ThemeSummary } from './lib/api';
  import { confirmDelete } from './lib/confirm';
  import { areas, type Area } from './lib/designValues';
  import { EditorForm } from './lib/editorForm.svelte';
  import { STANDARD_THEME } from './lib/appearance/state.svelte';
  import {
    areasUsing,
    choiceOf,
    chosenOf,
    deleteConsequence,
    mayDelete,
    mayEdit,
    packageOf,
    problemText,
    themeChoices,
    themeDisplayUrl,
    themeName,
    unappliedAreas,
  } from './lib/extensions';
  import { labelText, type Language, type MessageKey, type Params } from './lib/i18n';
  import type { Editor } from './lib/menu';
  import { sampleScenes, type PreviewTarget } from './lib/preview';
  import type { Column } from './lib/table';
  import type { ColorScheme } from './lib/theme';
  import { replayEntries, type ViewId } from './lib/views/directory';
  import Copy from '@lucide/svelte/icons/copy';
  import Download from '@lucide/svelte/icons/download';
  import Palette from '@lucide/svelte/icons/palette';
  import Pencil from '@lucide/svelte/icons/pencil';
  import MonitorPlay from '@lucide/svelte/icons/monitor-play';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** The language of the page. */
    language: Language;
    /** The themes as listed: the standard, built-in ones, own ones. */
    themes: ThemeSummary[];
    /** The look as it applies, with the choice stored; `null` until loaded. */
    appearance: Appearance | null;
    /** The lists are still being loaded. */
    loading: boolean;
    /** Runs a change, then loads the page's lists again; true if it worked. */
    change: (work: () => Promise<unknown>) => Promise<boolean>;
    /** The text of a refusal. */
    failed: (problem: unknown) => string;
    /** Says what a change did, above the page. */
    notify: (text: string) => void;
    /** The look after a new choice. */
    onappearance: (appearance: Appearance) => void;
    /** Downloads a theme as a package. */
    onexport: (id: string) => void;
    /** Opens the editor: a new theme, or one to edit or copy. */
    onopen: (editor: Editor) => void;
  }

  let {
    api,
    t,
    language,
    themes,
    appearance,
    loading,
    change,
    failed,
    notify,
    onappearance,
    onexport,
    onopen,
  }: Props = $props();

  /** The theme per area as chosen in the form. */
  let choice = $state<Record<Area, string>>({
    display: STANDARD_THEME,
    interface: STANDARD_THEME,
  });
  const form = new EditorForm(() => choice);

  const choices = $derived(themeChoices(themes));
  const unapplied = $derived(appearance === null ? [] : unappliedAreas(appearance));
  const chosen = $derived(appearance?.chosen ?? { display: null, interface: null });

  async function load() {
    choice = choiceOf(await api.appearance());
  }

  $effect(() => {
    // The look changed by a change on the page (a theme deleted or
    // replaced): show it, unless the form holds changes of its own.
    if (appearance === null) return;
    const next = choiceOf(appearance);
    if (form.dirty) return;
    choice = next;
    void form.filled();
  });

  async function save() {
    onappearance(await api.setAppearance(chosenOf(choice)));
  }

  // The previews: what each shows, and the theme chosen in the form.
  /** The scenes of the sample race; none while unknown (only live). */
  let scenes = $state<PreviewScene[]>([]);
  $effect(() => {
    api.previewSample().then(
      (sample) => (scenes = sampleScenes(sample)),
      () => (scene = 'live'),
    );
  });
  /** The view shown on the display: one with lanes, the first at first. */
  let view = $state<ViewId>(replayEntries()[0].id);
  /** The scene shown on the display: one of the sample race, or `live`. */
  let scene = $state<string>('racing');
  const pageScheme: ColorScheme =
    document.documentElement.dataset.theme === 'dark' ? 'dark' : 'light';
  let modes = $state<Record<Area, ColorScheme>>({ display: pageScheme, interface: pageScheme });
  /** The theme each preview shows; `undefined` while it loads. */
  let shown = $state<Record<Area, Theme | null | undefined>>({
    display: undefined,
    interface: undefined,
  });

  const targets = $derived<Record<Area, PreviewTarget>>({
    display: {
      area: 'display',
      view,
      scene: scenes.find((each) => each.scene === scene) ?? null,
    },
    interface: { area: 'interface' },
  });

  /** Loads the theme chosen for `area` whenever the choice changes. */
  function followChoice(area: Area) {
    $effect(() => {
      const id = choice[area];
      if (id === STANDARD_THEME) {
        shown[area] = null;
        return;
      }
      let current = true;
      api.theme(id).then(
        (theme) => {
          if (current) shown[area] = theme;
        },
        () => {
          if (current) shown[area] = undefined;
        },
      );
      return () => {
        current = false;
      };
    });
  }
  followChoice('display');
  followChoice('interface');

  /** The name of the theme `id`, as listed; the id if it is not. */
  function nameOf(id: string): string {
    const theme = themes.find((theme) => theme.id === id);
    return theme === undefined ? id : themeName(theme, t);
  }

  const usedText = (theme: ThemeSummary) =>
    areasUsing(theme.id, chosen)
      .map((area) => t(`themes.area.${area}`))
      .join(', ');

  const stateText = (theme: ThemeSummary) =>
    theme.problem
      ? problemText(theme.problem, t)
      : theme.id === STANDARD_THEME
        ? t('themes.default')
        : theme.builtin
          ? t('themes.built_in')
          : '';

  const columns = $derived<Column<ThemeSummary>[]>([
    { id: 'name', label: t('themes.name'), sort: (row) => themeName(row, t) },
    { id: 'id', label: t('themes.id'), sort: (row) => row.id },
    { id: 'version', label: t('themes.version'), sort: (row) => row.version },
    { id: 'used', label: t('themes.used'), sort: (row) => usedText(row) || null },
    { id: 'state', label: t('themes.state'), sort: (row) => stateText(row) || null },
    { id: 'actions', label: '' },
  ]);

  async function remove(theme: ThemeSummary) {
    const name = themeName(theme, t);
    const consequence = deleteConsequence(t, areasUsing(theme.id, chosen));
    if (!(await confirmDelete(t, name, consequence))) return;
    if (await change(() => api.deleteExtension(packageOf(theme.id)))) {
      notify(t('themes.deleted', { name }));
    }
  }
</script>

<SettingsForm
  {t}
  title={t('themes.choice_title')}
  help={t('themes.choice_help')}
  sub
  {load}
  onsave={save}
  {failed}
  {form}
>
  {#each areas as area (area)}
    <label>
      <span>{t(`themes.area.${area}`)}</span>
      <select bind:value={choice[area]}>
        {#each choices as theme (theme.id)}
          <option value={theme.id}>{themeName(theme, t)}</option>
        {/each}
      </select>
    </label>
  {/each}
  {#if unapplied.length > 0}
    <ul class="warning" role="status">
      {#each unapplied as area (area)}
        <li>{t(`themes.not_applied.${area}`, { name: nameOf(chosen[area] ?? '') })}</li>
      {/each}
    </ul>
  {/if}
</SettingsForm>

<section class="panel wide previews" aria-labelledby="theme-previews-title">
  <h3 id="theme-previews-title">{t('preview.title')}</h3>
  <p class="hint">{t('preview.help')}</p>
  <div class="preview-areas">
    {#each areas as area (area)}
      <section class="preview-area" aria-label={t(`themes.area.${area}`)}>
        <div class="fields preview-choice">
          <strong>{t(`themes.area.${area}`)}</strong>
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
            <select bind:value={modes[area]}>
              <option value="light">{t('settings.theme.light')}</option>
              <option value="dark">{t('settings.theme.dark')}</option>
            </select>
          </label>
        </div>
        <PreviewFrame
          target={targets[area]}
          mode={modes[area]}
          theme={shown[area]}
          title={t('preview.frame', { area: t(`themes.area.${area}`) })}
        />
      </section>
    {/each}
  </div>
</section>

{#snippet tools()}
  <button class="primary" onclick={() => onopen({ kind: 'new' })}>
    <Palette />{t('themes.new')}
  </button>
{/snippet}

<DataTable
  rows={themes}
  {columns}
  key={(row) => row.id}
  {t}
  label={t('themes.list')}
  empty={t('themes.none')}
  {loading}
  toolbar={tools}
>
  {#snippet cell(theme, column)}
    {#if column.id === 'name'}
      <strong>{themeName(theme, t)}</strong>
    {:else if column.id === 'id'}
      <code>{theme.id}</code>
    {:else if column.id === 'version'}
      {theme.version ?? ''}
    {:else if column.id === 'used'}
      {usedText(theme)}
    {:else if column.id === 'state'}
      {#if theme.problem}
        <span class="warning">{problemText(theme.problem, t)}</span>
      {:else if theme.builtin}
        <span class="state-badge">{stateText(theme)}</span>
      {/if}
    {:else}
      <div class="row-actions nowrap">
        {#if !theme.problem}
          <a
            class="button icon-only"
            href={themeDisplayUrl(theme.id)}
            target="_blank"
            rel="noopener"
            title={t('themes.open_display')}
            aria-label={t('themes.open_display')}
          >
            <MonitorPlay />
          </a>
        {/if}
        {#if mayEdit(theme)}
          <IconButton
            icon={Pencil}
            label={t('themes.edit')}
            onclick={() => onopen({ kind: 'edit', id: theme.id })}
          />
        {/if}
        {#if !theme.problem}
          <IconButton
            icon={Copy}
            label={t('themes.copy')}
            onclick={() => onopen({ kind: 'copy', id: theme.id })}
          />
        {/if}
        <IconButton
          icon={Download}
          label={t('themes.export')}
          onclick={() => onexport(packageOf(theme.id))}
        />
        {#if mayDelete(theme)}
          <DeleteButton label={t('themes.delete')} onclick={() => void remove(theme)} />
        {/if}
      </div>
    {/if}
  {/snippet}
</DataTable>

<style>
  .preview-areas {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
    gap: 20px;
  }

  .preview-area {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  .preview-choice {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 12px;
  }

  .preview-choice strong {
    flex-basis: 100%;
  }

  .previews h3 {
    margin: 0;
  }
</style>
