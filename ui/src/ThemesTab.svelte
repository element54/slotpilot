<script lang="ts">
  // The themes tab of the extensions page. At the top, in one line, the
  // theme of each area (the standard, built-in themes and those without a
  // problem), saved as soon as one is picked, with a warning where the
  // chosen one does not apply. Below it the list in groups: built in (the
  // standard first), one's own and those of uploaded packages, each theme
  // with the areas that use it and its problem; a button to make a new
  // theme sits at the head of one's own. A click on a row (or its eye)
  // opens the preview beside the list (below it on narrow screens, scrolled
  // into sight): the real page in one frame (PreviewFrame.svelte,
  // lib/preview.ts), the display on a race view at a scene of the sample
  // race or live, or the interface on its sample page, light or dark; with
  // buttons to use the theme for an area, edit it (one's own), copy it
  // (ThemeEditor.svelte, opened by the address) and open a race view with
  // it. Export and delete are on the tab of the packages. The logic is in
  // lib/themesTab.ts and lib/extensions.ts.
  import { tick } from 'svelte';
  import DataTable from './DataTable.svelte';
  import HelpTip from './HelpTip.svelte';
  import IconButton from './IconButton.svelte';
  import PreviewFrame from './PreviewFrame.svelte';
  import type { Api, Appearance, PreviewScene, Theme, ThemeSummary } from './lib/api';
  import { STANDARD_THEME } from './lib/appearance/state.svelte';
  import { areas, type Area } from './lib/designValues';
  import {
    areasUsing,
    choiceOf,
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
  import { choiceWith, previewArea, themeActions, themeGroups } from './lib/themesTab';
  import { replayEntries, type ViewId } from './lib/views/directory';
  import AppWindow from '@lucide/svelte/icons/app-window';
  import Copy from '@lucide/svelte/icons/copy';
  import Eye from '@lucide/svelte/icons/eye';
  import MonitorPlay from '@lucide/svelte/icons/monitor-play';
  import Palette from '@lucide/svelte/icons/palette';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Tv from '@lucide/svelte/icons/tv';
  import X from '@lucide/svelte/icons/x';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** The language of the page. */
    language: Language;
    /** The themes as listed: the standard, built-in ones, those of packages. */
    themes: ThemeSummary[];
    /** The look as it applies, with the choice stored; `null` until loaded. */
    appearance: Appearance | null;
    /** The lists are still being loaded. */
    loading: boolean;
    /** Runs a change, then loads the page's lists again; true if it worked. */
    change: (work: () => Promise<unknown>) => Promise<boolean>;
    /** Says what a change did, above the page. */
    notify: (text: string) => void;
    /** The look after a new choice. */
    onappearance: (appearance: Appearance) => void;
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
    notify,
    onappearance,
    onopen,
  }: Props = $props();

  const choices = $derived(themeChoices(themes));
  const groups = $derived(themeGroups(themes));
  const unapplied = $derived(appearance === null ? [] : unappliedAreas(appearance));
  const chosen = $derived(appearance?.chosen ?? { display: null, interface: null });
  /** The theme that applies per area. */
  const applied = $derived<Record<Area, string>>(
    appearance === null
      ? { display: STANDARD_THEME, interface: STANDARD_THEME }
      : choiceOf(appearance),
  );

  /** The name of the theme `id`, as listed; the id if it is not. */
  function nameOf(id: string): string {
    const theme = themes.find((theme) => theme.id === id);
    return theme === undefined ? id : themeName(theme, t);
  }

  /** Whether a choice is being saved: the next one waits for its answer,
   * as it is made from the look that answer brings. */
  let using = $state(false);

  /** Gives `area` the theme `id` at once; true if it worked. */
  async function use(area: Area, id: string): Promise<boolean> {
    if (appearance === null || using) return false;
    const look = appearance;
    using = true;
    try {
      const done = await change(async () => {
        onappearance(await api.setAppearance(choiceWith(look, area, id)));
      });
      if (done) notify(t(`themes.now_used.${area}`, { name: nameOf(id) }));
      return done;
    } finally {
      using = false;
    }
  }

  /** A theme picked in the choice at the top; put back if refused. */
  async function picked(area: Area, select: HTMLSelectElement) {
    const before = applied[area];
    if (!(await use(area, select.value))) select.value = before;
  }

  const columns = $derived<Column<ThemeSummary>[]>([
    { id: 'name', label: t('themes.name'), sort: (row) => themeName(row, t) },
    {
      id: 'used',
      label: t('themes.used'),
      sort: (row) => areasUsing(row.id, chosen).join(',') || null,
    },
    { id: 'state', label: t('themes.state') },
    { id: 'actions', label: '' },
  ]);

  // The preview: the theme clicked, while it is listed.
  let shownId = $state<string | null>(null);
  const shown = $derived(themes.find((theme) => theme.id === shownId) ?? null);
  const usable = $derived(shown !== null && !shown.problem);
  let area = $state<Area>('display');
  let mode = $state<ColorScheme>(
    document.documentElement.dataset.theme === 'dark' ? 'dark' : 'light',
  );

  let panel = $state<HTMLElement | null>(null);

  async function open(theme: ThemeSummary) {
    shownId = theme.id;
    area = previewArea(theme.id, chosen);
    await tick();
    panel?.scrollIntoView?.({ block: 'nearest', behavior: 'smooth' });
  }

  /** The scenes of the sample race; none while unknown (only live). */
  let scenes = $state<PreviewScene[]>([]);
  let loadedScenes = false;
  $effect(() => {
    if (shownId === null || loadedScenes) return;
    loadedScenes = true;
    api.previewSample().then(
      (sample) => (scenes = sampleScenes(sample)),
      () => (scene = 'live'),
    );
  });
  /** The view shown on the display: one with lanes, the first at first. */
  let view = $state<ViewId>(replayEntries()[0].id);
  /** The scene shown on the display: one of the sample race, or `live`. */
  let scene = $state<string>('racing');

  /** The theme of the preview (`null`: the standard); `undefined` while it
   * loads or when it cannot. */
  let theme = $state<Theme | null | undefined>(undefined);
  $effect(() => {
    const id = shownId;
    if (id === null || !usable) {
      theme = undefined;
      return;
    }
    if (id === STANDARD_THEME) {
      theme = null;
      return;
    }
    theme = undefined;
    let current = true;
    api.theme(id).then(
      (loaded) => {
        if (current) theme = loaded;
      },
      () => {
        if (current) theme = undefined;
      },
    );
    return () => {
      current = false;
    };
  });

  const target = $derived<PreviewTarget>(
    area === 'display'
      ? { area, view, scene: scenes.find((each) => each.scene === scene) ?? null }
      : { area },
  );
  const actions = $derived(shown === null ? [] : themeActions(shown, applied));
</script>

<section class="theme-choice" aria-labelledby="theme-choice-title">
  <div class="fields choice-row">
    <h3 class="subhead" id="theme-choice-title">
      {t('themes.choice_title')}<HelpTip
        {t}
        topic={t('themes.choice_title')}
        text={t('themes.choice_help')}
      />
    </h3>
    {#each areas as each (each)}
      <label>
        <span>{t(`themes.area.${each}`)}</span>
        <select
          value={applied[each]}
          disabled={appearance === null || using}
          onchange={(event) => void picked(each, event.currentTarget)}
        >
          {#each choices as choice (choice.id)}
            <option value={choice.id}>{themeName(choice, t)}</option>
          {/each}
        </select>
      </label>
    {/each}
  </div>
  {#if unapplied.length > 0}
    <ul class="warning" role="status">
      {#each unapplied as each (each)}
        <li>{t(`themes.not_applied.${each}`, { name: nameOf(chosen[each] ?? '') })}</li>
      {/each}
    </ul>
  {/if}
</section>

<div class="themes" class:previewing={shown !== null}>
  <div class="theme-groups" aria-label={t('themes.list')} role="group">
    {#if groups.length === 0}
      <p class="muted" role={loading ? 'status' : undefined}>
        {loading ? t('state.loading') : t('themes.none')}
      </p>
    {/if}
    {#each groups as { group, themes: rows } (group)}
      <section class="theme-group" aria-labelledby={`themes-group-${group}`}>
        <div class="group-head">
          <h3 class="subhead" id={`themes-group-${group}`}>{t(`themes.group.${group}`)}</h3>
          {#if group === 'own'}
            <button class="primary" onclick={() => onopen({ kind: 'new' })}>
              <Palette />{t('themes.new')}
            </button>
          {/if}
        </div>
        <DataTable
          {rows}
          {columns}
          key={(row) => row.id}
          {t}
          label={t(`themes.group.${group}`)}
          empty={t('themes.own_none')}
          search={false}
          rowOpen={(row) => void open(row)}
          rowClass={(row) => (row.id === shownId ? 'picked' : '')}
        >
          {#snippet cell(row, column)}
            {#if column.id === 'name'}
              <strong>{themeName(row, t)}</strong>
            {:else if column.id === 'used'}
              <span class="badges">
                {#each areasUsing(row.id, chosen) as used (used)}
                  <span class="state-badge">{t(`themes.area.${used}`)}</span>
                {/each}
              </span>
            {:else if column.id === 'state'}
              {#if row.problem}
                <span class="warning">{problemText(row.problem, t)}</span>
              {:else if row.id === STANDARD_THEME}
                <span class="state-badge">{t('themes.default')}</span>
              {/if}
            {:else}
              <div class="row-actions">
                <IconButton icon={Eye} label={t('themes.preview')} onclick={() => void open(row)} />
              </div>
            {/if}
          {/snippet}
        </DataTable>
      </section>
    {/each}
  </div>

  {#if shown !== null}
    <section class="panel theme-preview" aria-labelledby="theme-preview-title" bind:this={panel}>
      <div class="preview-head">
        <h3 id="theme-preview-title">
          {t('themes.preview_title', { name: themeName(shown, t) })}
        </h3>
        <IconButton icon={X} label={t('themes.preview_close')} onclick={() => (shownId = null)} />
      </div>
      {#if shown.problem}
        <p class="warning">{problemText(shown.problem, t)}</p>
      {:else}
        <div class="fields preview-choice">
          <label>
            <span>{t('themes.preview_area')}</span>
            <select bind:value={area}>
              {#each areas as each (each)}
                <option value={each}>{t(`themes.area.${each}`)}</option>
              {/each}
            </select>
          </label>
          <label>
            <span>{t('view.mode')}</span>
            <select bind:value={mode}>
              <option value="light">{t('settings.theme.light')}</option>
              <option value="dark">{t('settings.theme.dark')}</option>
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
        </div>
        {#if theme === undefined}
          <p class="hint" role="status">{t('state.loading')}</p>
        {:else}
          <PreviewFrame
            {target}
            {mode}
            {theme}
            title={t('themes.preview_frame', {
              name: themeName(shown, t),
              area: t(`themes.area.${area}`),
            })}
          />
        {/if}
        <p class="hint">{t('themes.preview_help')}</p>
        <div class="preview-actions">
          {#each actions as action (action)}
            {#if action === 'use_display' || action === 'use_interface'}
              {@const to = action === 'use_display' ? 'display' : 'interface'}
              <button disabled={using} onclick={() => void use(to, shown.id)}>
                {#if to === 'display'}<Tv />{:else}<AppWindow />{/if}{t(`themes.use.${to}`)}
              </button>
            {:else if action === 'edit'}
              <button onclick={() => onopen({ kind: 'edit', id: shown.id })}>
                <Pencil />{t('themes.edit')}
              </button>
            {:else if action === 'copy'}
              <button onclick={() => onopen({ kind: 'copy', id: shown.id })}>
                <Copy />{t('themes.copy')}
              </button>
            {:else}
              <a
                class="button"
                href={themeDisplayUrl(shown.id)}
                target="_blank"
                rel="noopener"
                title={t('themes.open_display')}
              >
                <MonitorPlay />{t('themes.open')}
              </a>
            {/if}
          {/each}
        </div>
      {/if}
    </section>
  {/if}
</div>

<style>
  .theme-choice {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  /* The choice per area in one line: the heading, then a select per area. */
  .choice-row {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 8px 16px;
  }

  .choice-row .subhead {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin: 0;
    align-self: center;
  }

  .theme-choice ul.warning {
    margin: 0;
  }

  /* The list, and the preview beside it once a theme is clicked; below it
     on narrow screens. */
  .themes {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-items: start;
    gap: 20px;
  }

  .themes.previewing {
    grid-template-columns: minmax(0, 1fr) minmax(0, 480px);
  }

  @media (max-width: 1100px) {
    .themes.previewing {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .theme-groups {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }

  .theme-group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .group-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .theme-group .subhead {
    margin: 0;
  }

  /* The columns line up from one group to the next. */
  .theme-group :global(table) {
    min-width: 30em;
    table-layout: fixed;
  }

  .theme-group :global(th:nth-child(2)) {
    width: 25%;
  }

  .theme-group :global(th:nth-child(3)) {
    width: 25%;
  }

  .theme-group :global(th:last-child) {
    width: 72px;
  }

  .badges {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  /* The row whose preview shows. */
  .theme-group :global(tr.picked > td) {
    background: var(--row-hover);
  }

  .theme-preview {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    margin-inline: 0;
  }

  .preview-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .theme-preview h3 {
    margin: 0;
  }

  .preview-choice {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 12px;
  }

  .preview-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
