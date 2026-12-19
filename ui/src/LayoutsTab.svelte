<script lang="ts">
  // The layouts tab of the extensions page: the layouts of one's own
  // (packages of the kind `layout`, race views made of blocks), each with a
  // sketch of where its blocks lie, its variants, version and problem, a
  // switch on and off, a preview on click, export, and on wide screens a
  // copy and delete (asking first); above the list a button to make a new
  // layout on the starter layout, below it the views built in that are made
  // of blocks, to copy as a layout of one's own. A phone only looks: the
  // list, a preview, on and off and export, with a hint. Edit shows where
  // the page gives `onedit`, the editor (LayoutEditor.svelte), which also
  // opens on a layout just made or copied. The preview is the real race
  // view in a frame (PreviewFrame.svelte) at a scene of the sample race or
  // live, beside sketches of every variant; only one, on click, as live
  // tiles per row would cost every row a page. The logic is in
  // lib/blockLayouts/tab.ts.
  import DataTable from './DataTable.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import IconButton from './IconButton.svelte';
  import PreviewFrame from './PreviewFrame.svelte';
  import type { Api, LayoutDetail, NewLayout, PreviewScene } from './lib/api';
  import {
    copyOfLayout,
    layoutActions,
    layoutPreview,
    layoutTemplates,
    mayMakeAt,
    newLayout,
    templateCopy,
    type ListedLayout,
  } from './lib/blockLayouts/tab';
  import { confirmDelete } from './lib/confirm';
  import { packageOf, problemText } from './lib/extensions';
  import { labelText, type Language, type MessageKey, type Params } from './lib/i18n';
  import { EDIT_MIN_WIDTH } from './lib/layoutEditor';
  import { sampleScenes, type PreviewTarget } from './lib/preview';
  import type { Column } from './lib/table';
  import type { ColorScheme } from './lib/theme';
  import LayoutSketch from './views/LayoutSketch.svelte';
  import Copy from '@lucide/svelte/icons/copy';
  import CopyPlus from '@lucide/svelte/icons/copy-plus';
  import Download from '@lucide/svelte/icons/download';
  import Eye from '@lucide/svelte/icons/eye';
  import LayoutDashboard from '@lucide/svelte/icons/layout-dashboard';
  import Pencil from '@lucide/svelte/icons/pencil';
  import X from '@lucide/svelte/icons/x';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** The layouts of one's own, as listed, with their layouts. */
    layouts: ListedLayout[];
    /** The lists are still being loaded. */
    loading: boolean;
    /** Runs a change, then loads the page's lists again; true if it worked. */
    change: (work: () => Promise<unknown>) => Promise<boolean>;
    /** Says what a change did, above the page. */
    notify: (text: string) => void;
    /** Downloads a layout as a package. */
    onexport: (id: string) => void;
    /** Opens the editor on the layout `id`; without it, no editing. */
    onedit?: (id: string) => void;
  }

  let { api, t, language, layouts, loading, change, notify, onexport, onedit }: Props = $props();

  let width = $state(window.innerWidth);
  const making = $derived(mayMakeAt(width));
  const templates = layoutTemplates();

  const variantsText = (layout: ListedLayout) =>
    layout.variants.map((variant) => t(`layouts.variant.${variant}`)).join(', ');

  const stateText = (layout: ListedLayout) =>
    layout.problem ? problemText(layout.problem, t) : '';

  const columns = $derived<Column<ListedLayout>[]>([
    { id: 'sketch', label: t('layouts.sketch') },
    { id: 'name', label: t('layouts.name'), sort: (row) => row.name },
    { id: 'id', label: t('layouts.id'), sort: (row) => row.id },
    { id: 'variants', label: t('layouts.variants'), sort: (row) => variantsText(row) || null },
    { id: 'version', label: t('layouts.version'), sort: (row) => row.version },
    { id: 'enabled', label: t('layouts.enabled'), sort: (row) => (row.enabled ? 1 : 0) },
    { id: 'state', label: t('layouts.state'), sort: (row) => stateText(row) || null },
    { id: 'actions', label: '' },
  ]);

  /** Makes a layout as `body` says, then opens it in the editor if there
   * is one. */
  async function make(body: NewLayout) {
    const made: { layout?: LayoutDetail } = {};
    const done = await change(async () => {
      made.layout = await api.createLayout(body);
    });
    if (!done || made.layout === undefined) return;
    notify(t('layouts.made', { name: made.layout.name }));
    onedit?.(made.layout.id);
  }

  async function switchLayout(layout: ListedLayout, input: HTMLInputElement) {
    const on = input.checked;
    if (await change(() => api.setExtensionEnabled(layout.id, on))) {
      notify(t(on ? 'layouts.switched_on' : 'layouts.switched_off', { name: layout.name }));
    } else {
      input.checked = layout.enabled;
    }
  }

  async function remove(layout: ListedLayout) {
    if (!(await confirmDelete(t, layout.name))) return;
    if (await change(() => api.deleteExtension(packageOf(layout.id)))) {
      notify(t('layouts.deleted', { name: layout.name }));
    }
  }

  // The preview: the layout clicked, while it is listed and can be drawn.
  let picked = $state<string | null>(null);
  const shown = $derived(
    layouts.find((layout) => layout.id === picked && layout.layout !== null) ?? null,
  );
  const preview = $derived(shown === null ? null : layoutPreview(shown));

  /** The scenes of the sample race; none while unknown (only live). */
  let scenes = $state<PreviewScene[]>([]);
  /** The scene shown: one of the sample race, or `live`. */
  let scene = $state<string>('racing');
  let loadedScenes = false;
  $effect(() => {
    if (picked === null || loadedScenes) return;
    loadedScenes = true;
    api.previewSample().then(
      (sample) => (scenes = sampleScenes(sample)),
      () => (scene = 'live'),
    );
  });
  const mode: ColorScheme = document.documentElement.dataset.theme === 'dark' ? 'dark' : 'light';
  const target = $derived<PreviewTarget | null>(
    preview?.kind === 'live'
      ? {
          area: 'display',
          view: preview.view,
          scene: scenes.find((each) => each.scene === scene) ?? null,
        }
      : null,
  );
</script>

<svelte:window bind:innerWidth={width} />

<div class="layouts-intro">
  <p class="hint">{t('layouts.hint')}</p>
  {#if !making}
    <p class="hint" role="note">{t('layouts.narrow', { width: EDIT_MIN_WIDTH })}</p>
  {/if}
</div>

{#snippet tools()}
  {#if making}
    <button class="primary" onclick={() => void make(newLayout(t))}>
      <LayoutDashboard />{t('layouts.new')}
    </button>
  {/if}
{/snippet}

<DataTable
  rows={layouts}
  {columns}
  key={(row) => row.id}
  {t}
  label={t('layouts.list')}
  empty={t('layouts.none')}
  {loading}
  toolbar={tools}
>
  {#snippet cell(layout, column)}
    {#if column.id === 'sketch'}
      {#if layout.layout !== null}
        <!-- A shortcut for the mouse: the row's eye is the same button
             for the keyboard and screen readers. -->
        <button
          class="sketch"
          tabindex="-1"
          aria-hidden="true"
          onclick={() => (picked = layout.id)}
          title={t('layouts.preview')}
        >
          <LayoutSketch layout={layout.layout} />
        </button>
      {/if}
    {:else if column.id === 'name'}
      <strong>{layout.name}</strong>
    {:else if column.id === 'id'}
      <code>{layout.id}</code>
    {:else if column.id === 'variants'}
      {variantsText(layout)}
    {:else if column.id === 'version'}
      {layout.version ?? ''}
    {:else if column.id === 'enabled'}
      <input
        type="checkbox"
        role="switch"
        aria-label={t('layouts.enabled_of', { name: layout.name })}
        checked={layout.enabled}
        onchange={(event) => void switchLayout(layout, event.currentTarget)}
      />
    {:else if column.id === 'state'}
      {#if layout.problem}
        <span class="warning">{stateText(layout)}</span>
      {/if}
    {:else}
      <div class="row-actions nowrap">
        {#each layoutActions(layout, width, onedit !== undefined) as action (action)}
          {#if action === 'preview'}
            <IconButton
              icon={Eye}
              label={t('layouts.preview')}
              onclick={() => (picked = layout.id)}
            />
          {:else if action === 'edit'}
            <IconButton
              icon={Pencil}
              label={t('layouts.edit')}
              onclick={() => onedit?.(layout.id)}
            />
          {:else if action === 'copy'}
            <IconButton
              icon={Copy}
              label={t('layouts.copy')}
              onclick={() => void make(copyOfLayout(t, layout))}
            />
          {:else if action === 'export'}
            <IconButton
              icon={Download}
              label={t('layouts.export')}
              onclick={() => onexport(packageOf(layout.id))}
            />
          {:else}
            <DeleteButton label={t('layouts.delete')} onclick={() => void remove(layout)} />
          {/if}
        {/each}
      </div>
    {/if}
  {/snippet}
</DataTable>

{#if shown !== null && preview !== null}
  <section class="panel wide layout-preview" aria-labelledby="layout-preview-title">
    <div class="preview-head">
      <h3 id="layout-preview-title">{t('layouts.preview_title', { name: shown.name })}</h3>
      <IconButton icon={X} label={t('layouts.preview_close')} onclick={() => (picked = null)} />
    </div>
    <p class="hint">{t('layouts.preview_help')}</p>
    {#if shown.layout !== null}
      <div class="variant-sketches">
        {#each shown.variants as variant (variant)}
          <figure class={`variant ${variant}`}>
            <LayoutSketch layout={shown.layout} {variant} />
            <figcaption>{t(`layouts.variant.${variant}`)}</figcaption>
          </figure>
        {/each}
      </div>
    {/if}
    {#if target !== null}
      <div class="fields preview-choice">
        <label>
          <span>{t('preview.scene')}</span>
          <select bind:value={scene}>
            {#each scenes as each (each.scene)}
              <option value={each.scene}>{t(`preview.scene.${each.scene}`)}</option>
            {/each}
            <option value="live">{t('preview.scene.live')}</option>
          </select>
        </label>
      </div>
      <PreviewFrame {target} {mode} title={t('layouts.preview_frame', { name: shown.name })} />
    {:else if preview.kind === 'off'}
      <p class="hint">{t('layouts.preview_off')}</p>
    {:else if preview.kind === 'waiting'}
      <p class="hint">{t('layouts.preview_waiting')}</p>
    {:else}
      <p class="warning">{t('layouts.preview_problem')}</p>
    {/if}
  </section>
{/if}

{#if making && templates.length > 0}
  <section class="templates" aria-labelledby="layout-templates-title">
    <h3 class="subhead" id="layout-templates-title">{t('layouts.templates')}</h3>
    <p class="hint">{t('layouts.templates_hint')}</p>
    <ul class="template-list">
      {#each templates as template (template.id)}
        <li class="panel template">
          <div class="template-sketch"><LayoutSketch layout={template.layout.layout} /></div>
          <strong>{labelText(template.title, t, language)}</strong>
          <button onclick={() => void make(templateCopy(t, language, template))}>
            <CopyPlus />{t('layouts.template_copy')}
          </button>
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .layouts-intro {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .layouts-intro .hint {
    margin: 0;
  }

  /* The sketch in a row opens the preview: a small picture, no button
     look. */
  button.sketch {
    display: block;
    width: 96px;
    padding: 0;
    border: 0;
    background: none;
    cursor: pointer;
  }

  .layout-preview {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-inline: 0;
  }

  .preview-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .layout-preview h3,
  .layout-preview .hint {
    margin: 0;
  }

  .variant-sketches {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 16px;
  }

  .variant {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    margin: 0;
  }

  .variant.wide {
    width: 160px;
  }

  .variant.tall {
    width: 90px;
  }

  .variant.phone {
    width: 74px;
  }

  .preview-choice {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 12px;
  }

  .templates {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .templates .subhead,
  .templates .hint {
    margin: 0;
  }

  .template-list {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .template-sketch {
    width: 160px;
  }

  .template {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    width: max-content;
    margin-inline: 0;
  }
</style>
