<script lang="ts">
  // The layout editor of the extensions page: a layout of one's own (a race
  // view made of blocks) to change, a new one on the starter layout, or a
  // copy. On the left the real race view in a frame (PreviewFrame.svelte)
  // at the size of the variant edited, at a scene of the sample race or
  // live, with the drag layer over it (LayoutCanvas.svelte), where blocks
  // are selected, moved and resized on the grid as the preview draws it;
  // above it the variants (across, upright, phone: added as a copy of
  // another, removed). On the right the name and two tabs: the blocks (the
  // palette by group, to drag onto the preview or add with a button; the
  // blocks of the variant in drawing order, to select, reorder and remove;
  // the form of the block selected: its place, its image and its settings)
  // and the grid (columns, rows, spacing, the rows and columns that fit
  // their content). Blocks there is none of (a plugin's that is gone, off
  // or too old) are marked. Images chosen get `blob:` addresses this editor
  // owns and releases. Saving makes the layout first (new or copy), then
  // puts its images, then the layout; a refusal shows at its place.
  // Leaving with changes asks first (EditorPanel). Narrow screens only get
  // a hint: layouts are edited from `EDIT_MIN_WIDTH`. The logic is in
  // lib/layoutEditor.ts; see docs/development/ui.md, "The layout editor".
  import { onDestroy, tick, untrack } from 'svelte';
  import DeleteButton from './DeleteButton.svelte';
  import DescribedForm from './DescribedForm.svelte';
  import PlaceholderPicker from './PlaceholderPicker.svelte';
  import EditorPanel from './EditorPanel.svelte';
  import IconButton from './IconButton.svelte';
  import ImageUpload from './ImageUpload.svelte';
  import LayoutCanvas from './LayoutCanvas.svelte';
  import PreviewFrame from './PreviewFrame.svelte';
  import Tabs from './Tabs.svelte';
  import FieldFrame from './form/FieldFrame.svelte';
  import NumberField from './form/NumberField.svelte';
  import type { Api, LayoutDetail, PackageTarget, PreviewScene } from './lib/api';
  import { choosePackage, type PackageOption } from './lib/packageChoice';
  import {
    IMAGE_BLOCKS,
    MAX_BLOCKS,
    variantNames,
    type PlacedBlock,
    type Variant,
    type VariantName,
  } from './lib/blockLayouts/format';
  import { EditorForm } from './lib/editorForm.svelte';
  import { reasonOnlyText } from './lib/extensions';
  import {
    IMAGE_ACCEPT,
    THEME_IMAGE_BYTES,
    checkedFile,
    fieldProblem,
    problemText,
    type DescribedField,
    type FormValues,
    type ImageField as ImageDescription,
  } from './lib/form/described';
  import { labelText, type Language, type MessageKey, type Params } from './lib/i18n';
  import { limitParams } from './lib/limits';
  import {
    EDIT_MIN_WIDTH,
    MAX_NAME,
    PALETTE_DRAG,
    addBlock,
    addVariant,
    blockTitle,
    blockValues,
    canAddBlock,
    canEditAt,
    copyName,
    draftFrom,
    draftProblems,
    draftUrls,
    emptyFits,
    fileUrl,
    gridForm,
    gridValue,
    missingBlocks,
    moveBlock,
    newBlock,
    paletteGroups,
    placeForm,
    placeValue,
    previewDetail,
    refusalPlace,
    removeBlock,
    removeVariant,
    replaceBlock,
    saveLayout,
    setBlockImage,
    starterDraft,
    tidyFiles,
    withBlockValues,
    withFit,
    withGridValue,
    withPlaceValue,
    withVariant,
    type Cell,
    type GridKey,
    type LayoutDraft,
    type LayoutPlace,
    type PlaceKey,
    type PreviewMeasure,
    type SaveTarget,
  } from './lib/layoutEditor';
  import type { Editor } from './lib/menu';
  import { previewSize, sampleScenes, type PreviewTarget } from './lib/preview';
  import type { ColorScheme } from './lib/theme';
  import { blockEntry, type BlockEntry } from './lib/views/blockEntries';
  import { TEXT_KEYS } from './lib/blocks/text';
  import { placeholderChoices, textProblem } from './lib/blocks/textPlaceholders';
  import { LAYOUT_DRAFT_VIEW } from './lib/views/viewIds';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Plus from '@lucide/svelte/icons/plus';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** What the address names: a new layout, or one to edit or copy. */
    editor: Editor;
    /** Runs a change, then loads the page's lists again; true if it
     * worked. A refusal shows above the page. */
    change: (work: () => Promise<unknown>) => Promise<boolean>;
    /** The text of a refusal. */
    failed: (problem: unknown) => string;
    /** Shows what keeps the layout from being edited or saved, above the
     * page. */
    onerror: (text: string) => void;
    /** Says what saving did, above the page. */
    notify: (text: string) => void;
    /** Back to the list. */
    onback: () => void;
    /** The packages made here, which a new one can go into. */
    packages: PackageOption[];
  }

  let { api, t, language, editor, change, failed, onerror, notify, onback, packages }: Props =
    $props();

  const uid = $props.id();
  type EditorTab = 'blocks' | 'grid';
  const editorTabs: EditorTab[] = ['blocks', 'grid'];

  let width = $state(window.innerWidth);
  let height = $state(window.innerHeight);
  /** Whether this screen edits layouts; narrower ones only get a hint. */
  const editable = $derived(canEditAt(width));

  /** The name of the layout the draft started from; `null` for a new one. */
  let sourceName = $state<string | null>(null);
  let loaded = $state(false);
  /** What the form holds; empty until it is filled. */
  let draft = $state.raw<LayoutDraft>(starterDraft(''));
  let target: SaveTarget = { editing: null, copyOf: null };
  let tab = $state<EditorTab>('blocks');
  /** The variant edited. */
  let variantName = $state<VariantName>('wide');
  /** The index of the block selected, on the preview and in the list. */
  let selected = $state<number | null>(null);
  /** Save was tried: every problem shows. */
  let tried = $state(false);
  /** A refusal of the service at its place, while the place holds what
   * was refused. */
  let refused = $state.raw<{ place: LayoutPlace; text: string; value: string } | null>(null);
  /** An image that could not be taken. */
  let imageError = $state<string | null>(null);
  let editorElement = $state<HTMLElement | null>(null);

  const form = new EditorForm(() => draft);

  // Fills the form once for the editor the address names, and only then:
  // what filling reads besides, such as the UI language of a new one's
  // starter texts, never fills it anew, which would throw away the draft.
  $effect(() => {
    const shown = editor;
    let current = true;
    untrack(() => void fill(shown, () => current));
    return () => {
      current = false;
    };
  });

  async function fill(shown: Editor, current: () => boolean) {
    loaded = false;
    if (shown.kind === 'new') {
      sourceName = null;
      draft = starterDraft(t('layouts.new_name'));
      target = { editing: null, copyOf: null };
    } else {
      let detail: LayoutDetail;
      try {
        detail = await api.layout(shown.id);
      } catch (problem) {
        if (!current()) return;
        onerror(failed(problem));
        onback();
        return;
      }
      if (!current()) return;
      sourceName = detail.name;
      const copy = shown.kind === 'copy';
      draft = draftFrom(detail, copy ? copyName(t, detail.name) : detail.name);
      target = copy
        ? {
            editing: null,
            copyOf: detail.id,
            copied: detail.layout as unknown as SaveTarget['copied'],
          }
        : { editing: detail.id, copyOf: null };
    }
    tab = 'blocks';
    variantName = 'wide';
    selected = null;
    tried = false;
    refused = null;
    imageError = null;
    measure = null;
    loaded = true;
    void form.filled();
  }

  const title = $derived(
    editor.kind === 'new'
      ? t('layout_editor.new_title')
      : sourceName === null
        ? t('layout_editor.loading')
        : t(editor.kind === 'copy' ? 'layout_editor.copy_title' : 'layout_editor.edit_title', {
            name: sourceName,
          }),
  );

  // The images chosen are this editor's: those the layout no longer names
  // are released at once, the rest once it closes.
  const owned = new Set<string>();
  $effect(() => {
    for (const url of draftUrls(draft)) owned.add(url);
    const tidied = tidyFiles(draft);
    if (tidied.released.length === 0) return;
    for (const url of tidied.released) {
      URL.revokeObjectURL(url);
      owned.delete(url);
    }
    draft = tidied.draft;
  });
  onDestroy(() => {
    for (const url of owned) URL.revokeObjectURL(url);
  });

  // ---- the variant edited and its blocks ----

  const variants = $derived(variantNames.filter((name) => draft.layout.variants[name]));
  const variant = $derived<Variant>(
    draft.layout.variants[variantName] ?? draft.layout.variants.wide,
  );
  const blocks = $derived(variant.blocks);
  const block = $derived(selected !== null ? blocks[selected] : undefined);
  const entry = $derived(block === undefined ? null : blockEntry(block.block));
  const missing = $derived(missingBlocks(variant));
  const palette = $derived(paletteGroups());

  function setVariant(next: Variant) {
    draft = { ...draft, layout: withVariant(draft.layout, variantName, next) };
  }

  function setBlock(index: number, next: PlacedBlock) {
    const current = variant.blocks[index];
    if (current !== undefined) setVariant(replaceBlock(variant, index, next));
  }

  function showVariant(name: VariantName) {
    if (name === variantName) return;
    variantName = name;
    selected = null;
  }

  function addOneVariant(name: VariantName) {
    draft = { ...draft, layout: addVariant(draft.layout, name, variantName) };
    showVariant(name);
  }

  function removeShownVariant() {
    const name = variantName;
    if (name === 'wide') return;
    variantName = 'wide';
    selected = null;
    draft = { ...draft, layout: removeVariant(draft.layout, name) };
  }

  function select(index: number | null) {
    selected = index;
    if (index !== null) tab = 'blocks';
  }

  function add(entryOf: BlockEntry, at?: Cell) {
    if (!canAddBlock(variant)) return;
    setVariant(addBlock(variant, newBlock(entryOf, variant, at)));
    select(variant.blocks.length - 1);
  }

  function dropped(type: string, cell: Cell) {
    const found = blockEntry(type);
    if (found !== null) add(found, cell);
  }

  function move(index: number, to: number) {
    setVariant(moveBlock(variant, index, to));
    if (selected === index) selected = to;
    else if (selected === to) selected = index;
  }

  function remove(index: number) {
    setVariant(removeBlock(variant, index));
    if (selected === null) return;
    if (selected === index) selected = null;
    else if (selected > index) selected -= 1;
  }

  function setPlace(index: number, key: PlaceKey, value: number | null) {
    const current = variant.blocks[index];
    if (current !== undefined) setBlock(index, withPlaceValue(current, key, value));
  }

  function setGrid(key: GridKey, value: number | null) {
    setVariant(withGridValue(variant, key, value));
  }

  function setFit(axis: 'rows' | 'columns', index: number, fit: boolean) {
    setVariant(withFit(variant, axis, index, fit));
  }

  // ---- the settings of the block selected ----

  /** The values of the settings' form of the block selected. */
  let settings = $state<FormValues>({});
  /** Which block the form holds the settings of. */
  const settingsOf = $derived(
    block === undefined ? null : `${variantName} ${selected} ${block.block}`,
  );
  $effect(() => {
    void settingsOf;
    untrack(() => {
      settings = block === undefined ? {} : blockValues(block, entry);
    });
  });
  // What the form changes goes into the block.
  $effect(() => {
    const values = $state.snapshot(settings) as FormValues;
    untrack(() => {
      if (selected === null || block === undefined || entry === null) return;
      const next = withBlockValues(block, entry, values);
      if (JSON.stringify(next) !== JSON.stringify(block)) setBlock(selected, next);
    });
  });

  // ---- images ----

  const imageDescription: ImageDescription = {
    type: 'image',
    key: 'image',
    label: '',
    accept: IMAGE_ACCEPT,
    max_bytes: THEME_IMAGE_BYTES,
  };

  /** How ImageUpload hands an image on: checked as the service checks it
   * (kind and size, never converted), or the problem. */
  async function prepareImage(file: File): Promise<Blob | string> {
    const checked = await checkedFile(imageDescription, file);
    return checked instanceof Blob ? checked : problemText(t, language, checked);
  }

  // ---- the preview ----

  /** What the preview measured of the variant it draws. */
  let measure = $state.raw<PreviewMeasure | null>(null);
  /** The draft as the preview draws it; `null` while it breaks a rule. */
  const detail = $derived(previewDetail(draft));
  /** The last draft that kept the rules, which the preview keeps showing. */
  let shown = $state.raw<LayoutDetail | null>(null);
  $effect(() => {
    if (detail !== null) shown = detail;
  });
  /** The variant as the preview draws it, from the last draft that kept
   * the rules. */
  const shownVariant = $derived(
    (shown?.layout.variants[variantName] as Variant | undefined) ?? null,
  );

  /** The scenes of the sample race; none while unknown (only live). */
  let scenes = $state<PreviewScene[]>([]);
  /** The scene shown: one of the sample race, or `live`. */
  let scene = $state<string>('racing');
  $effect(() => {
    api.previewSample().then(
      (sample) => (scenes = sampleScenes(sample)),
      () => (scene = 'live'),
    );
  });
  const mode: ColorScheme = document.documentElement.dataset.theme === 'dark' ? 'dark' : 'light';
  const previewTarget = $derived<PreviewTarget>({
    area: 'display',
    view: LAYOUT_DRAFT_VIEW,
    scene: scenes.find((each) => each.scene === scene) ?? null,
    shape: variantName,
  });
  const size = $derived(previewSize(previewTarget));
  /** The most the preview may be high: what the window leaves. */
  const previewHeight = $derived(Math.max(320, height - 280));
  const fits = $derived(emptyFits(measure, variantName, variant));

  // ---- problems ----

  const problems = $derived(draftProblems(draft));

  /** What the draft holds at `place`, to tell whether a refusal still
   * applies. */
  function valueAt(place: LayoutPlace): string {
    switch (place.area) {
      case 'name':
        return JSON.stringify(draft.name);
      case 'layout':
        return JSON.stringify(draft.layout);
      case 'variant':
        return JSON.stringify(draft.layout.variants[place.variant] ?? null);
      case 'block':
        return JSON.stringify(draft.layout.variants[place.variant]?.blocks[place.index] ?? null);
    }
  }

  const reasonText = (reason: string) => reasonOnlyText(t, reason) ?? '';

  /** The problems at places `matches` takes: a refusal while it applies,
   * and after Save was tried the rules of a layout. */
  function problemsAt(matches: (place: LayoutPlace) => boolean): string[] {
    const texts: string[] = [];
    if (refused !== null && matches(refused.place) && valueAt(refused.place) === refused.value) {
      texts.push(refused.text);
    }
    if (tried) {
      for (const problem of problems) {
        if (matches(problem.place)) texts.push(reasonText(problem.reason));
      }
    }
    return [...new Set(texts.filter((text) => text !== ''))];
  }

  const firstAt = (matches: (place: LayoutPlace) => boolean) => problemsAt(matches)[0] ?? null;

  const nameError = $derived(firstAt((place) => place.area === 'name'));
  const layoutError = $derived(firstAt((place) => place.area === 'layout'));
  /** A problem of the variant edited at a value of its grid (`null`: the
   * variant as a whole). */
  const variantError = (key: string | null) =>
    firstAt(
      (place) => place.area === 'variant' && place.variant === variantName && place.key === key,
    );
  /** The grid's form names the padding in two fields. */
  const gridError = (key: GridKey) =>
    variantError(key === 'padding_y' || key === 'padding_x' ? 'padding' : key);
  /** A problem of the block `index` of the variant edited at its `key`
   * (`null`: the block as a whole). */
  const blockError = (index: number, key: string | null) =>
    firstAt(
      (place) =>
        place.area === 'block' &&
        place.variant === variantName &&
        place.index === index &&
        place.key === key,
    );
  /** The problems of the block `index`'s settings, by key. */
  function settingErrors(index: number): Record<string, string> {
    const errors: Record<string, string> = {};
    const general = blockError(index, 'settings');
    for (const field of entry?.settings ?? []) {
      if ('key' in field) {
        const own = firstAt(
          (place) =>
            place.area === 'block' &&
            place.variant === variantName &&
            place.index === index &&
            place.setting === field.key,
        );
        if (own !== null) errors[field.key] = own;
      }
    }
    if (general !== null && Object.keys(errors).length === 0) errors[''] = general;
    // What is wrong with the placeholders of a text shows at once; it keeps
    // no layout from being saved, since a display shows such a text as
    // written.
    if (entry?.type === 'text') {
      for (const key of TEXT_KEYS) {
        const text = settings[key];
        const problem = typeof text === 'string' ? textProblem(text, t) : null;
        if (problem !== null && errors[key] === undefined) errors[key] = problem;
      }
    }
    return errors;
  }

  /** The placeholders a text may insert. */
  const textChoices = $derived(placeholderChoices(t));

  /** The text `key` of the block, empty while it has none. */
  function textOf(key: string): string {
    const text = settings[key];
    return typeof text === 'string' ? text : '';
  }
  /** Whether the block `index` has a problem anywhere, for its row. */
  const blockFails = (index: number) =>
    problemsAt(
      (place) => place.area === 'block' && place.variant === variantName && place.index === index,
    ).length > 0;
  /** Whether a variant has a problem anywhere, for its button. */
  const variantFails = (name: VariantName) =>
    problemsAt((place) => 'variant' in place && place.variant === name).length > 0;

  /** The problem a number of the form shows: the rules' at it, else its
   * own (a number out of range). */
  function numberError(found: string | null, described: DescribedField, value: unknown) {
    if (found !== null) return found;
    const own = fieldProblem(described, value as number | null);
    return own === null ? null : problemText(t, language, own);
  }

  /** Shows `place`: its variant, its block and its tab. */
  function showPlace(place: LayoutPlace) {
    if (place.area === 'variant') {
      showVariant(place.variant);
      tab = place.key === 'blocks' ? 'blocks' : 'grid';
    } else if (place.area === 'block') {
      showVariant(place.variant);
      select(place.index);
    }
  }

  /** Scrolls to the first field with a problem, once it shows. */
  async function showProblem() {
    await tick();
    const found = editorElement?.querySelector('[aria-invalid="true"], [role="alert"]');
    found?.scrollIntoView({ block: 'center' });
  }

  async function save(): Promise<boolean> {
    tried = true;
    refused = null;
    if (problems.length > 0) {
      showPlace(problems[0].place);
      onerror(t('layout_editor.problems'));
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
    const answer: { detail?: LayoutDetail } = {};
    const saved = await change(async () => {
      try {
        answer.detail = await saveLayout(api, { ...target, package: where }, draft, (id, made) => {
          // Made now: saving again changes it, as it is in its package.
          target = { editing: id, copyOf: null };
          draft = made;
        });
      } catch (problem) {
        const found = refusalPlace(problem, draft, t);
        if (found !== null) {
          refused = { ...found, value: valueAt(found.place) };
          showPlace(found.place);
        }
        throw problem;
      }
    });
    if (!saved) void showProblem();
    if (saved && answer.detail) {
      notify(t('layout_editor.saved', { name: answer.detail.name }));
    }
    return saved;
  }

  const variantLabel = (name: VariantName) => t(`layouts.variant.${name}`);
  const listOf = (indices: readonly number[]) => indices.map((index) => index + 1).join(', ');
</script>

<svelte:window bind:innerWidth={width} bind:innerHeight={height} />

{#snippet settingExtra(field: DescribedField, id: string)}
  {#if entry?.type === 'text' && TEXT_KEYS.includes(field.key)}
    <PlaceholderPicker
      label={t('blocks.text.insert')}
      groups={textChoices}
      field={id}
      text={textOf(field.key)}
      oninsert={(text) => (settings[field.key] = text)}
    />
  {/if}
{/snippet}

{#snippet numberControl(
  id: string,
  described: DescribedField,
  value: number | null,
  found: string | null,
  set: (value: number | null) => void,
)}
  {@const problem = numberError(found, described, value)}
  {@const help = typeof described.help === 'string' ? described.help : ''}
  <FieldFrame
    {id}
    label={typeof described.label === 'string' ? described.label : ''}
    {help}
    {problem}
  >
    <NumberField
      field={described as Extract<DescribedField, { type: 'number' }>}
      {id}
      placeholder=""
      unit={'unit' in described && typeof described.unit === 'string' ? described.unit : ''}
      describedBy={[help && `${id}-help`, problem && `${id}-problem`].filter(Boolean).join(' ') ||
        undefined}
      invalid={problem !== null}
      bind:value={() => value, set}
      ontouch={() => {}}
    />
  </FieldFrame>
{/snippet}

{#snippet canvas(scale: number)}
  {#if shownVariant !== null && editable}
    <!-- A stale canvas draws blocks the draft no longer has: inert, so
         neither the mouse nor the keyboard changes the draft through it. -->
    <div class="canvas-wrap" class:stale={detail === null} inert={detail === null}>
      <LayoutCanvas
        {t}
        {language}
        name={variantName}
        variant={shownVariant}
        {measure}
        {size}
        {scale}
        missing={missingBlocks(shownVariant)}
        bind:selected={() => selected, (index) => select(index)}
        onblock={(index, next) => {
          if (detail !== null) setBlock(index, next);
        }}
        onremove={(index) => {
          if (detail !== null) remove(index);
        }}
        onadd={(type, cell) => {
          if (detail !== null) dropped(type, cell);
        }}
      />
    </div>
  {/if}
{/snippet}

{#if !editable}
  <EditorPanel {t} {title} {onback} wide>
    <p class="hint" role="note">{t('layout_editor.narrow', { width: EDIT_MIN_WIDTH })}</p>
  </EditorPanel>
{:else}
  <EditorPanel {t} {title} {form} onsave={save} {onback} saveDisabled={!loaded} wide novalidate>
    {#if !loaded}
      <p class="hint">{t('layout_editor.loading')}</p>
    {:else}
      <div class="layout-editor" bind:this={editorElement}>
        <section class="layout-stage" aria-labelledby="{uid}-preview">
          <h3 id="{uid}-preview" class="visually-hidden">{t('layout_editor.preview')}</h3>
          <div class="stage-head">
            <div class="variant-choice" role="group" aria-label={t('layout_editor.variants')}>
              {#each variants as name (name)}
                <button
                  type="button"
                  class="small"
                  class:primary={name === variantName}
                  aria-pressed={name === variantName}
                  onclick={() => showVariant(name)}
                >
                  {variantLabel(name)}
                  {#if variantFails(name)}<TriangleAlert />{/if}
                </button>
              {/each}
              {#each variantNames.filter((name) => !variants.includes(name)) as name (name)}
                <button type="button" class="small" onclick={() => addOneVariant(name)}>
                  <Plus />{t('layout_editor.variant_add', { variant: variantLabel(name) })}
                </button>
              {/each}
              {#if variantName !== 'wide'}
                <DeleteButton
                  label={t('layout_editor.variant_remove', { variant: variantLabel(variantName) })}
                  onclick={removeShownVariant}
                />
              {/if}
            </div>
            <label class="scene">
              <span>{t('preview.scene')}</span>
              <select bind:value={scene}>
                {#each scenes as each (each.scene)}
                  <option value={each.scene}>{t(`preview.scene.${each.scene}`)}</option>
                {/each}
                <option value="live">{t('preview.scene.live')}</option>
              </select>
            </label>
          </div>
          <PreviewFrame
            target={previewTarget}
            {mode}
            title={t('layout_editor.preview_frame', { name: draft.name })}
            height={previewHeight}
            layout={shown}
            onblocks={(next) => (measure = next)}
            overlay={canvas}
          />
          {#if variantError(null)}<p class="error" role="alert">{variantError(null)}</p>{/if}
          {#if layoutError}<p class="error" role="alert">{layoutError}</p>{/if}
          {#if detail === null || missing.length > 0 || fits.rows.length > 0 || fits.columns.length > 0}
            <ul class="warning" role="status">
              {#if detail === null}
                <li>{t('layout_editor.stale')}</li>
              {/if}
              {#if missing.length > 0}
                <li>
                  {t('layout_editor.missing_list', {
                    blocks: missing.map((index) => blocks[index].block).join(', '),
                  })}
                </li>
              {/if}
              {#if fits.rows.length > 0}
                <li>{t('layout_editor.empty_rows', { rows: listOf(fits.rows) })}</li>
              {/if}
              {#if fits.columns.length > 0}
                <li>{t('layout_editor.empty_columns', { columns: listOf(fits.columns) })}</li>
              {/if}
            </ul>
          {/if}
          <p class="hint">{t('layout_editor.variant_help')}</p>
        </section>

        <div class="layout-form">
          <p class="hint">{t('layout_editor.hint')}</p>
          <label>
            <span>{t('layout_editor.name')}</span>
            <input
              value={draft.name}
              oninput={(event) => (draft = { ...draft, name: event.currentTarget.value })}
              autocomplete="off"
              maxlength={MAX_NAME}
              aria-invalid={nameError !== null || undefined}
              aria-describedby={nameError ? `${uid}-name-problem` : undefined}
            />
            {#if nameError}
              <span class="error" id="{uid}-name-problem" role="alert">{nameError}</span>
            {/if}
          </label>
          <Tabs
            tabs={editorTabs.map((id) => ({ id, label: t(`layout_editor.tab.${id}`) }))}
            bind:selected={tab}
            label={t('layout_editor.tabs', { variant: variantLabel(variantName) })}
            id="layout-editor"
          >
            <div class="tab-body">
              {#if tab === 'blocks'}
                <section class="palette" aria-labelledby="{uid}-palette">
                  <h3 id="{uid}-palette" class="subhead">{t('layout_editor.palette')}</h3>
                  <p class="hint">{t('layout_editor.palette_help')}</p>
                  {#each palette as group (group.group)}
                    <div class="palette-group" role="group" aria-labelledby="{uid}-{group.group}">
                      <span class="palette-name" id="{uid}-{group.group}">
                        {t(`layout_editor.palette.${group.group}`)}
                      </span>
                      <div class="palette-entries">
                        {#each group.entries as each (each.type)}
                          {@const Icon = each.icon}
                          <button
                            type="button"
                            class="small palette-entry"
                            draggable="true"
                            disabled={!canAddBlock(variant)}
                            title={labelText(each.names.note, t, language)}
                            ondragstart={(event) =>
                              event.dataTransfer?.setData(PALETTE_DRAG, each.type)}
                            onclick={() => add(each)}
                          >
                            <Icon />{labelText(each.names.title, t, language)}
                          </button>
                        {/each}
                      </div>
                    </div>
                  {/each}
                  {#if !canAddBlock(variant)}
                    <p class="hint">{t('layout_editor.blocks_full', { max: MAX_BLOCKS })}</p>
                  {/if}
                </section>

                <section class="block-list" aria-labelledby="{uid}-blocks">
                  <h3 id="{uid}-blocks" class="subhead">
                    {t('layout_editor.blocks', { variant: variantLabel(variantName) })}
                  </h3>
                  <p class="hint">{t('layout_editor.blocks_help')}</p>
                  {#if variantError('blocks')}
                    <p class="error" role="alert">{variantError('blocks')}</p>
                  {/if}
                  {#if blocks.length === 0}
                    <p class="muted">{t('layout_editor.blocks_none')}</p>
                  {/if}
                  <ol>
                    {#each blocks as each, index (index)}
                      {@const fails = blockFails(index)}
                      {@const gone = missing.includes(index)}
                      <li class:chosen={selected === index}>
                        <button
                          type="button"
                          class="block-pick"
                          aria-current={selected === index ? 'true' : undefined}
                          onclick={() => select(index)}
                        >
                          {blockTitle(each, t, language)}
                          {#if fails || gone}
                            <span
                              class="mark"
                              class:fails
                              title={fails
                                ? t('layout_editor.problems')
                                : t('layout_editor.missing')}
                            >
                              <TriangleAlert />
                              <span class="visually-hidden">
                                {fails ? t('layout_editor.problems') : t('layout_editor.missing')}
                              </span>
                            </span>
                          {/if}
                        </button>
                        <span class="row-actions">
                          <IconButton
                            icon={ArrowUp}
                            label={t('layout_editor.move_up')}
                            disabled={index === 0}
                            onclick={() => move(index, index - 1)}
                          />
                          <IconButton
                            icon={ArrowDown}
                            label={t('layout_editor.move_down')}
                            disabled={index === blocks.length - 1}
                            onclick={() => move(index, index + 1)}
                          />
                          <DeleteButton
                            label={t('layout_editor.remove')}
                            onclick={() => remove(index)}
                          />
                        </span>
                      </li>
                    {/each}
                  </ol>
                </section>

                <section class="block-form" aria-labelledby="{uid}-block">
                  {#if selected === null || block === undefined}
                    <h3 id="{uid}-block" class="subhead">{t('layout_editor.block')}</h3>
                    <p class="hint">{t('layout_editor.block_none')}</p>
                  {:else}
                    {@const index = selected}
                    {@const current = block}
                    {@const whole = blockError(index, null) ?? blockError(index, 'block')}
                    <h3 id="{uid}-block" class="subhead">
                      {t('layout_editor.block_title', { name: blockTitle(current, t, language) })}
                    </h3>
                    {#if entry === null}
                      <p class="warning" role="note">{t('layout_editor.missing')}</p>
                    {:else if labelText(entry.names.note, t, language) !== ''}
                      <p class="hint">{labelText(entry.names.note, t, language)}</p>
                    {/if}
                    {#if whole}<p class="error" role="alert">{whole}</p>{/if}
                    {#each placeForm(variant, t) as group (group.key)}
                      <fieldset class="value-group">
                        <legend>{group.label}</legend>
                        {#each group.fields as described (described.key)}
                          {@const key = described.key as PlaceKey}
                          {@render numberControl(
                            `${uid}-place-${key}`,
                            described,
                            placeValue(current, key),
                            blockError(index, key),
                            (value) => setPlace(index, key, value),
                          )}
                        {/each}
                      </fieldset>
                    {/each}
                    {#if IMAGE_BLOCKS.includes(current.block)}
                      <FieldFrame
                        id="{uid}-image"
                        label={t('layout_editor.image')}
                        help={t('layout_editor.image_help', limitParams)}
                        problem={blockError(index, 'image') ?? imageError}
                        group
                      >
                        <ImageUpload
                          {t}
                          image={current.image ? fileUrl(draft, current.image) : null}
                          fallback={t('layout_editor.image_none')}
                          chooseLabel={t('layout_editor.image_choose')}
                          removeLabel={t('layout_editor.image_remove')}
                          accept={IMAGE_ACCEPT}
                          prepare={prepareImage}
                          onerror={(text) => (imageError = text)}
                          onpick={(image) =>
                            (draft = setBlockImage(draft, variantName, index, image))}
                          onremove={current.image
                            ? () => (draft = setBlockImage(draft, variantName, index, null))
                            : undefined}
                        />
                      </FieldFrame>
                    {/if}
                    {#if entry !== null && entry.settings.length > 0}
                      {@const errors = settingErrors(index)}
                      <fieldset class="settings">
                        <legend>{t('layout_editor.settings')}</legend>
                        {#if errors['']}<p class="error" role="alert">{errors['']}</p>{/if}
                        {#key settingsOf}
                          <DescribedForm
                            {t}
                            {language}
                            description={entry.settings}
                            bind:values={settings}
                            showProblems={tried}
                            {errors}
                            extra={settingExtra}
                          />
                        {/key}
                      </fieldset>
                    {:else if entry !== null}
                      <p class="muted">{t('layout_editor.settings_none')}</p>
                    {/if}
                  {/if}
                </section>
              {:else}
                <section class="grid-form" aria-labelledby="{uid}-grid">
                  <h3 id="{uid}-grid" class="subhead">
                    {t('layout_editor.grid_title', { variant: variantLabel(variantName) })}
                  </h3>
                  {#each gridForm(t) as group (group.key)}
                    <fieldset class="value-group">
                      <legend>{group.label}</legend>
                      {#each group.fields as described (described.key)}
                        {@const key = described.key as GridKey}
                        {@render numberControl(
                          `${uid}-grid-${key}`,
                          described,
                          gridValue(variant, key),
                          gridError(key),
                          (value) => setGrid(key, value),
                        )}
                      {/each}
                      {#if typeof group.help === 'string'}<p class="hint">{group.help}</p>{/if}
                    </fieldset>
                  {/each}
                  <p class="hint">{t('layout_editor.fit_help')}</p>
                  {#each ['rows', 'columns'] as const as axis (axis)}
                    {@const fitKey = axis === 'rows' ? 'fit_rows' : 'fit_columns'}
                    {@const count = Number.isInteger(variant[axis]) ? variant[axis] : 0}
                    <fieldset class="fits">
                      <legend>{t(`layout_editor.${fitKey}`)}</legend>
                      {#if variantError(fitKey)}
                        <p class="error" role="alert">{variantError(fitKey)}</p>
                      {/if}
                      <div class="fit-list">
                        {#each Array.from({ length: count }, (_, at) => at) as at (at)}
                          <label class="check">
                            <input
                              type="checkbox"
                              checked={variant[fitKey].includes(at)}
                              aria-label={t(`layout_editor.fit_${axis}_one`, { n: at + 1 })}
                              onchange={(event) => setFit(axis, at, event.currentTarget.checked)}
                            />
                            {at + 1}
                          </label>
                        {/each}
                      </div>
                    </fieldset>
                  {/each}
                </section>
              {/if}
            </div>
          </Tabs>
        </div>
      </div>
    {/if}
  </EditorPanel>
{/if}

<style>
  .layout-editor {
    display: grid;
    grid-template-columns: minmax(0, 3fr) minmax(320px, 2fr);
    gap: 24px;
    align-items: start;
  }

  /* The preview stays in view while the form scrolls. */
  .layout-stage {
    position: sticky;
    top: 16px;
  }

  .layout-stage,
  .layout-form,
  .tab-body,
  .palette,
  .block-list,
  .block-form,
  .grid-form {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  .tab-body {
    padding-top: 12px;
  }

  .subhead,
  .hint,
  .muted,
  ul.warning,
  p.warning {
    margin: 0;
  }

  .stage-head {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    justify-content: space-between;
    gap: 12px;
  }

  .variant-choice,
  .palette-entries {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .scene {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  /* While the draft breaks a rule the preview shows it as it was: no
     dragging or keys then (inert), the fields name what to fix. */
  .canvas-wrap {
    position: absolute;
    inset: 0;
  }

  .canvas-wrap.stale {
    pointer-events: none;
    opacity: 0.4;
  }

  .palette-group {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .palette-name {
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--muted);
  }

  .palette-entry {
    cursor: grab;
  }

  /* The blocks in drawing order, the one selected marked. */
  .block-list ol {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 280px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  .block-list li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 2px 4px;
    border-radius: var(--radius, 6px);
  }

  .block-list li.chosen {
    background: var(--row-hover);
  }

  .block-pick {
    flex: 1;
    min-width: 0;
    justify-content: flex-start;
    overflow: hidden;
    border: none;
    background: none;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .block-list li.chosen .block-pick {
    font-weight: 600;
  }

  .mark {
    display: inline-flex;
    color: var(--highlight);
  }

  .mark.fails {
    color: var(--button-danger);
  }

  .row-actions {
    display: flex;
    gap: 4px;
  }

  .value-group {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(160px, 1fr));
    align-items: start;
    gap: 12px 16px;
  }

  .fit-list {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
  }

  .fit-list .check {
    flex-direction: row;
    align-items: center;
    gap: 4px;
  }

  label .error,
  p.error {
    margin: 0;
    font-weight: normal;
  }
</style>
