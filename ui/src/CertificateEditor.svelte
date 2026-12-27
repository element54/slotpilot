<script lang="ts">
  // The certificate design editor of the extensions page: a new design on
  // the starter layout, a copy of one's own or one's own to change. On the
  // left the page (CertificateCanvas.svelte), drawn as print draws it with
  // the sample data chosen below it, where fields are selected, dragged
  // and resized; it warns of texts that run out of their field and of
  // little contrast to the paper. On the right the name and three tabs:
  // the fields (their list in drawing order, to add, reorder and remove,
  // and the form of the field selected, made of the form/ components), the
  // page (upright or across, paper, background, logo) and the fonts of its
  // own. Files chosen get `blob:` addresses this editor owns and releases.
  // Saving makes the design first (new or copy), then puts its files,
  // then the design; a refusal shows at its place. Leaving with changes
  // asks first (EditorPanel). The logic is in lib/certificateEditor.ts.
  import { onDestroy, tick, untrack } from 'svelte';
  import CertificateCanvas from './CertificateCanvas.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import EditorPanel from './EditorPanel.svelte';
  import FilePicker from './FilePicker.svelte';
  import IconButton from './IconButton.svelte';
  import ImageUpload from './ImageUpload.svelte';
  import Tabs from './Tabs.svelte';
  import ChoiceField from './form/ChoiceField.svelte';
  import ColorField from './form/ColorField.svelte';
  import FieldFrame from './form/FieldFrame.svelte';
  import NumberField from './form/NumberField.svelte';
  import SwitchField from './form/SwitchField.svelte';
  import type {
    Api,
    CertificateDesignDetail,
    CertificateField,
    CertificateFieldKind,
    CertificatePage,
    PrintSettings,
    PackageTarget,
  } from './lib/api';
  import { choosePackage, type PackageOption } from './lib/packageChoice';
  import { designLogo } from './lib/certificateDesign/render';
  import { MAX_FIELDS, MAX_FONTS, fieldKinds, pageSize } from './lib/certificateDesign/validate';
  import {
    MAX_NAME,
    addField,
    addFontFile,
    addImageField,
    canAddField,
    copyName,
    draftDetail,
    draftFrom,
    draftProblems,
    draftUrls,
    editorField,
    fieldForm,
    fieldName,
    fieldValue,
    framed,
    fileUrl,
    formKeyOf,
    lowContrastFields,
    moveField,
    refusalPlace,
    removeField,
    removeFontFile,
    replaceField,
    sampleCertificate,
    saveDesign,
    setBackground,
    setFieldImage,
    setFontFile,
    setLogo,
    starterDraft,
    tidyFiles,
    withFieldValue,
    withKind,
    withPage,
    type CertificateDraft,
    type DesignPlace,
    type FieldFormKey,
    type Frame,
    type SampleChoice,
    type SaveTarget,
  } from './lib/certificateEditor';
  import { EditorForm } from './lib/editorForm.svelte';
  import { reasonOnlyText } from './lib/extensions';
  import {
    FONT_ACCEPT,
    IMAGE_ACCEPT,
    THEME_FONT_BYTES,
    THEME_IMAGE_BYTES,
    checkedFile,
    familyFromFileName,
    fieldProblem,
    problemText,
    type ChoiceField as ChoiceDescription,
    type ColorField as ColorDescription,
    type DescribedField,
    type FontField as FontDescription,
    type ImageField as ImageDescription,
  } from './lib/form/described';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { limitParams } from './lib/limits';
  import type { Editor } from './lib/menu';
  import { certificateLogos, loadPrintSettings } from './lib/printLogo';
  import { FirstLogo } from './lib/firstLogo.svelte';
  import { appearance } from './lib/appearance/state.svelte';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import FileType from '@lucide/svelte/icons/file-type';
  import ImagePlus from '@lucide/svelte/icons/image-plus';
  import Plus from '@lucide/svelte/icons/plus';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** What the address names: a new design, or one to edit or copy. */
    editor: Editor;
    /** Runs a change, then loads the page's lists again; true if it
     * worked. A refusal shows above the page. */
    change: (work: () => Promise<unknown>) => Promise<boolean>;
    /** The text of a refusal. */
    failed: (problem: unknown) => string;
    /** Shows what keeps the design from being edited or saved, above the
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
  type EditorTab = 'fields' | 'page' | 'fonts';
  const editorTabs: EditorTab[] = ['fields', 'page', 'fonts'];

  /** The design the draft started from; `null` for a new one. */
  let source = $state.raw<CertificateDesignDetail | null>(null);
  let loaded = $state(false);
  /** What the form holds; empty until it is filled. */
  let draft = $state.raw<CertificateDraft>({
    name: '',
    design: { page: 'portrait', paper: '#ffffff', fonts: [], fields: [] },
    saved: {},
    added: {},
  });
  let target: SaveTarget = { editing: null, copyOf: null };
  let tab = $state<EditorTab>('fields');
  /** The index of the field selected, on the page and in the list. */
  let selected = $state<number | null>(null);
  /** Save was tried: every problem shows. */
  let tried = $state(false);
  /** A refusal of the service at its place, while the place holds what
   * was refused. */
  let refused = $state.raw<{ place: DesignPlace; text: string; value: string } | null>(null);
  /** A file that could not be taken, by where it was chosen. */
  let fileErrors = $state<Record<string, string | null>>({});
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
      source = null;
      draft = starterDraft('', t);
      target = { editing: null, copyOf: null };
    } else {
      let detail: CertificateDesignDetail;
      try {
        detail = await api.certificateDesign(shown.id);
      } catch (problem) {
        if (!current()) return;
        onerror(failed(problem));
        onback();
        return;
      }
      if (!current()) return;
      source = detail;
      const copy = shown.kind === 'copy';
      draft = draftFrom(detail, copy ? copyName(t, detail.name) : detail.name);
      target = copy
        ? {
            editing: null,
            copyOf: detail.id,
            copied: detail.design as unknown as SaveTarget['copied'],
          }
        : { editing: detail.id, copyOf: null };
    }
    tab = 'fields';
    selected = null;
    tried = false;
    refused = null;
    fileErrors = {};
    loaded = true;
    void form.filled();
  }

  const title = $derived(
    editor.kind === 'new'
      ? t('certificate_designs.editor.new_title')
      : source === null
        ? t('certificate_designs.editor.loading')
        : t(
            editor.kind === 'copy'
              ? 'certificate_designs.editor.copy_title'
              : 'certificate_designs.editor.edit_title',
            { name: source.name },
          ),
  );

  // The files chosen are this editor's: those the design no longer names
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

  // ---- changes of the draft ----

  const fields = $derived(draft.design.fields);
  const field = $derived(selected !== null ? fields[selected] : undefined);
  const families = $derived(draft.design.fonts.map((font) => font.family));

  function setDesign(design: CertificateDraft['design']) {
    draft = { ...draft, design };
  }

  function setField(index: number, next: CertificateField) {
    setDesign(replaceField(draft.design, index, next));
  }

  function setFrame(index: number, frame: Frame, top: number) {
    const current = draft.design.fields[index];
    if (current !== undefined) setField(index, framed(current, frame, top));
  }

  function setPage(page: CertificatePage) {
    if (page === 'portrait' || page === 'landscape') setDesign(withPage(draft.design, page));
  }

  function select(index: number | null) {
    selected = index;
    if (index !== null) tab = 'fields';
  }

  let addKind = $state<CertificateFieldKind>('text');

  function add() {
    if (addKind === 'image' || !canAddField(draft.design)) return;
    setDesign(addField(draft.design, editorField(addKind, draft.design.page, t)));
    select(draft.design.fields.length - 1);
  }

  async function addImage(file: File) {
    const image = await checkedImage(file, 'add');
    if (image === null) return;
    const next = addImageField(draft, image);
    if (next === draft) return;
    draft = next;
    select(draft.design.fields.length - 1);
  }

  function move(index: number, to: number) {
    setDesign(moveField(draft.design, index, to));
    if (selected === index) selected = to;
    else if (selected === to) selected = index;
  }

  function remove(index: number) {
    setDesign(removeField(draft.design, index));
    if (selected === null) return;
    if (selected === index) selected = null;
    else if (selected > index) selected -= 1;
  }

  function changeKind(index: number, kind: CertificateFieldKind) {
    const current = draft.design.fields[index];
    const text = kind === 'text' ? { text: t('certificate_designs.editor.new_text') } : {};
    setField(index, withKind(current, kind, text));
  }

  function setValue(index: number, key: FieldFormKey, value: string | number | boolean | null) {
    const current = draft.design.fields[index];
    if (current !== undefined) setField(index, withFieldValue(current, key, value));
  }

  // ---- files ----

  const imageDescription: ImageDescription = {
    type: 'image',
    key: 'image',
    label: '',
    accept: IMAGE_ACCEPT,
    max_bytes: THEME_IMAGE_BYTES,
  };
  const fontDescription: FontDescription = {
    type: 'font',
    key: 'font',
    label: '',
    accept: FONT_ACCEPT,
    max_bytes: THEME_FONT_BYTES,
  };

  /** An image chosen, checked as the service checks it (kind and size,
   * never converted); `null` when it is refused, the problem shown at
   * `where`. */
  async function checkedImage(file: File, where: string): Promise<Blob | null> {
    const checked = await checkedFile(imageDescription, file);
    if (checked instanceof Blob) {
      fileErrors[where] = null;
      return checked;
    }
    fileErrors[where] = problemText(t, language, checked);
    return null;
  }

  /** How ImageUpload hands an image on: checked, or the problem. */
  async function prepareImage(file: File): Promise<Blob | string> {
    const checked = await checkedFile(imageDescription, file);
    return checked instanceof Blob ? checked : problemText(t, language, checked);
  }

  /** Adds a font file as a font of its own, named after the file unless
   * `family` is given; the family, `null` when the file is refused. */
  async function addFont(file: File, where: string, family?: string): Promise<string | null> {
    const checked = await checkedFile(fontDescription, file);
    if (!(checked instanceof Blob)) {
      fileErrors[where] = problemText(t, language, checked);
      return null;
    }
    const name = family ?? (familyFromFileName(file.name) || 'Font');
    if (!families.includes(name) && families.length >= MAX_FONTS) {
      fileErrors[where] = t('certificate_designs.editor.fonts_full', { max: MAX_FONTS });
      return null;
    }
    fileErrors[where] = null;
    draft = addFontFile(draft, name, checked);
    return name;
  }

  async function fieldFont(index: number, file: File) {
    const family = await addFont(file, 'field-font');
    if (family !== null) setValue(index, 'family', family);
  }

  const fileName = (path: string) => path.split('/').pop() ?? path;

  // ---- problems ----

  const problems = $derived(draftProblems(draft));

  /** What the draft holds at `place`, to tell whether a refusal still
   * applies. */
  function valueAt(place: DesignPlace): string {
    switch (place.area) {
      case 'name':
        return JSON.stringify(draft.name);
      case 'design':
        return JSON.stringify(draft.design[place.key] ?? null);
      case 'font':
        return JSON.stringify(draft.design.fonts[place.index] ?? null);
      case 'field':
        return JSON.stringify(draft.design.fields[place.index] ?? null);
    }
  }

  const reasonText = (reason: string) => reasonOnlyText(t, reason) ?? '';

  /** The problems at places `matches` takes: a refusal while it applies,
   * and after Save was tried the rules of a design. */
  function problemsAt(matches: (place: DesignPlace) => boolean): string[] {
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

  const firstAt = (matches: (place: DesignPlace) => boolean) => problemsAt(matches)[0] ?? null;

  const nameError = $derived(firstAt((place) => place.area === 'name'));
  const designError = (key: string) =>
    firstAt((place) => place.area === 'design' && place.key === key);
  const fontError = (index: number) =>
    firstAt((place) => place.area === 'font' && place.index === index);
  /** A problem of the field `index` at the form's `key` (`null`: the
   * field as a whole). */
  const fieldError = (index: number, key: string | null) =>
    firstAt(
      (place) => place.area === 'field' && place.index === index && formKeyOf(place.key) === key,
    );
  /** Whether the field `index` has a problem anywhere, for its row. */
  const fieldFails = (index: number) =>
    problemsAt((place) => place.area === 'field' && place.index === index).length > 0;

  /** The problem a value of the form shows: the service's or the rules'
   * at it, else its own (a number out of range, a colour not in hex). */
  function valueError(index: number, described: DescribedField): string | null {
    const found = fieldError(index, described.key);
    if (found !== null) return found;
    const current = draft.design.fields[index];
    if (current === undefined || described.type === 'image') return null;
    const own = fieldProblem(described, fieldValue(current, described.key as FieldFormKey));
    return own === null ? null : problemText(t, language, own);
  }

  /** Shows `place`: opens its tab and selects its field. */
  function showPlace(place: DesignPlace) {
    if (place.area === 'field') select(place.index);
    else if (place.area === 'font') tab = 'fonts';
    else if (place.area === 'design') {
      tab = place.key === 'fonts' ? 'fonts' : place.key === 'fields' ? 'fields' : 'page';
    }
  }

  /** Scrolls to the first field with a problem, once it shows. */
  async function showProblem() {
    await tick();
    const shown = editorElement?.querySelector('[aria-invalid="true"], [role="alert"]');
    shown?.scrollIntoView({ block: 'center' });
  }

  async function save(): Promise<boolean> {
    tried = true;
    refused = null;
    if (problems.length > 0) {
      showPlace(problems[0].place);
      onerror(t('certificate_designs.editor.problems'));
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
    const answer: { detail?: CertificateDesignDetail } = {};
    const saved = await change(async () => {
      try {
        answer.detail = await saveDesign(api, { ...target, package: where }, draft, (id, made) => {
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
      notify(t('certificate_designs.editor.saved', { name: answer.detail.name }));
    }
    return saved;
  }

  // ---- the page and its sample ----

  let sampleChoice = $state<SampleChoice>({ kind: 'race', team: false, longName: false });
  const sample = $derived(sampleCertificate(sampleChoice, language, t));
  const detail = $derived(draftDetail(draft));
  const paper = $derived(pageSize(draft.design.page));

  /** Where the logos of printouts are; `null` while not known. */
  let printSettings = $state<PrintSettings | null>(null);
  $effect(() => {
    void loadPrintSettings(api).then((settings) => (printSettings = settings));
  });
  /** The logo a certificate would show: the first that loads of its chain. */
  const firstLogo = new FirstLogo(() =>
    certificateLogos(
      designLogo(detail, location.origin),
      printSettings,
      printSettings?.track_logo ?? null,
      appearance.logo('display', 'light'),
    ),
  );
  const logo = $derived(firstLogo.shown);

  let overflowing = $state<number[]>([]);
  const lowContrast = $derived(lowContrastFields(draft.design));
  const namesOf = (indices: number[]) =>
    indices
      .filter((index) => fields[index] !== undefined)
      .map((index) => fieldName(fields[index], t))
      .join(', ');

  // ---- descriptions of the page tab's values ----

  const pageDescription: ChoiceDescription = $derived({
    type: 'choice',
    key: 'page',
    label: t('certificate_designs.editor.page'),
    required: true,
    options: (['portrait', 'landscape'] as const).map((value) => ({
      value,
      label: t(`certificate_designs.page.${value}`),
    })),
  });
  const paperDescription: ColorDescription = $derived({
    type: 'color',
    key: 'paper',
    label: t('certificate_designs.editor.paper'),
    required: true,
    default: '#ffffff',
  });
  const kindDescription: ChoiceDescription = $derived({
    type: 'choice',
    key: 'kind',
    label: t('certificate_designs.editor.kind'),
    required: true,
    options: fieldKinds.map((kind) => ({ value: kind, label: t(`certificate.field.${kind}`) })),
  });
</script>

<svelte:head>
  <!-- The bundled fonts certificates may use, as in the print view. -->
  <link rel="stylesheet" href="/fonts/certificates.css" />
</svelte:head>

{#snippet valueControl(index: number, current: CertificateField, described: DescribedField)}
  {@const id = `${uid}-field-${described.key}`}
  {@const key = described.key as FieldFormKey}
  {@const problem = valueError(index, described)}
  {@const help = typeof described.help === 'string' ? described.help : ''}
  {@const describedBy =
    [help && `${id}-help`, problem && `${id}-problem`].filter(Boolean).join(' ') || undefined}
  {@const invalid = problem !== null}
  <FieldFrame
    {id}
    label={typeof described.label === 'string' ? described.label : ''}
    {help}
    {problem}
    group={described.type === 'image'}
    check={described.type === 'switch'}
  >
    {#if described.type === 'switch'}
      <SwitchField
        field={described}
        {id}
        {describedBy}
        {invalid}
        bind:value={() => fieldValue(current, key) === true, (value) => setValue(index, key, value)}
        ontouch={() => {}}
      />
    {:else if described.type === 'text'}
      <textarea
        {id}
        rows="3"
        maxlength={described.max_length}
        aria-required="true"
        aria-invalid={invalid || undefined}
        aria-describedby={describedBy}
        value={String(fieldValue(current, key) ?? '')}
        oninput={(event) => setValue(index, key, event.currentTarget.value)}></textarea>
    {:else if described.type === 'number'}
      <NumberField
        field={described}
        {id}
        placeholder=""
        unit={typeof described.unit === 'string' ? described.unit : ''}
        {describedBy}
        {invalid}
        bind:value={
          () => fieldValue(current, key) as number | null, (value) => setValue(index, key, value)
        }
        ontouch={() => {}}
      />
    {:else if described.type === 'choice'}
      <ChoiceField
        {t}
        {language}
        field={described}
        {id}
        placeholder=""
        {describedBy}
        {invalid}
        bind:value={
          () => String(fieldValue(current, key) ?? ''), (value) => setValue(index, key, value)
        }
        ontouch={() => {}}
      />
      {#if key === 'family'}
        <div>
          <FilePicker
            label={t('certificate_designs.editor.font_file')}
            icon={FileType}
            accept={FONT_ACCEPT}
            onpick={(files) => void fieldFont(index, files[0])}
          />
        </div>
        {#if fileErrors['field-font']}
          <p class="error" role="alert">{fileErrors['field-font']}</p>
        {/if}
      {/if}
    {:else if described.type === 'color'}
      <ColorField
        {t}
        {language}
        field={described}
        {id}
        placeholder=""
        {describedBy}
        {invalid}
        bind:value={
          () => String(fieldValue(current, key) ?? ''), (value) => setValue(index, key, value)
        }
        ontouch={() => {}}
      />
    {:else if described.type === 'image'}
      {@const path = String(fieldValue(current, key) ?? '')}
      <ImageUpload
        {t}
        image={path === '' ? null : fileUrl(draft, path)}
        fallback={t('certificate.field.image')}
        chooseLabel={t('certificate_designs.editor.image_choose')}
        removeLabel=""
        accept={IMAGE_ACCEPT}
        prepare={prepareImage}
        onerror={(text) => (fileErrors['field-image'] = text)}
        onpick={(image) => (draft = setFieldImage(draft, index, image))}
      />
      {#if fileErrors['field-image']}
        <p class="error" role="alert">{fileErrors['field-image']}</p>
      {/if}
    {/if}
  </FieldFrame>
{/snippet}

<EditorPanel {t} {title} {form} onsave={save} {onback} saveDisabled={!loaded} wide novalidate>
  {#if !loaded}
    <p class="hint">{t('certificate_designs.editor.loading')}</p>
  {:else}
    <div
      class="certificate-editor"
      style:--page-ratio={paper.width / paper.height}
      bind:this={editorElement}
    >
      <section class="certificate-page" aria-label={t('certificate.canvas.page')}>
        <CertificateCanvas
          design={detail}
          bind:selected={() => selected, (index) => select(index)}
          certificate={sample.certificate}
          texts={sample.texts}
          subtitle={sample.subtitle}
          photo={sample.photo}
          carImage={sample.carImage}
          {logo}
          {language}
          {t}
          onframe={setFrame}
          onremove={remove}
          onoverflow={(indices) => (overflowing = indices)}
        />
        {#if overflowing.length > 0 || lowContrast.length > 0}
          <ul class="warning" role="status">
            {#if overflowing.length > 0}
              <li>{t('certificate_designs.editor.overflow', { fields: namesOf(overflowing) })}</li>
            {/if}
            {#if lowContrast.length > 0}
              <li>{t('certificate_designs.editor.contrast', { fields: namesOf(lowContrast) })}</li>
            {/if}
          </ul>
        {/if}
        <fieldset class="fields sample">
          <legend>{t('certificate_designs.editor.sample')}</legend>
          <label>
            <span>{t('certificate_designs.editor.sample_kind')}</span>
            <select bind:value={sampleChoice.kind}>
              {#each ['race', 'series', 'evening'] as const as kind (kind)}
                <option value={kind}>{t(`certificate_designs.editor.sample.${kind}`)}</option>
              {/each}
            </select>
          </label>
          <label class="check">
            <input type="checkbox" bind:checked={sampleChoice.team} />
            {t('certificate_designs.editor.sample_team')}
          </label>
          <label class="check">
            <input type="checkbox" bind:checked={sampleChoice.longName} />
            {t('certificate_designs.editor.sample_long')}
          </label>
        </fieldset>
      </section>

      <div class="certificate-form">
        <p class="hint">{t('certificate_designs.editor.hint')}</p>
        <label>
          <span>{t('certificate_designs.editor.name')}</span>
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
          tabs={editorTabs.map((id) => ({ id, label: t(`certificate_designs.editor.tab.${id}`) }))}
          bind:selected={tab}
          label={t('certificate_designs.editor.tabs')}
          id="certificate-editor"
        >
          <div class="tab-body">
            {#if tab === 'fields'}
              <section class="field-list" aria-labelledby="{uid}-fields">
                <h3 id="{uid}-fields" class="subhead">{t('certificate_designs.editor.fields')}</h3>
                <p class="hint">{t('certificate_designs.editor.fields_help')}</p>
                {#if designError('fields')}
                  <p class="error" role="alert">{designError('fields')}</p>
                {/if}
                <ol>
                  {#each fields as each, index (index)}
                    <li class:chosen={selected === index}>
                      <button
                        type="button"
                        class="field-pick"
                        aria-current={selected === index ? 'true' : undefined}
                        onclick={() => select(index)}
                      >
                        {fieldName(each, t)}
                        {#if fieldFails(index) || overflowing.includes(index)}
                          <span
                            class="mark"
                            class:fails={fieldFails(index)}
                            title={fieldFails(index)
                              ? t('certificate_designs.editor.problems')
                              : t('certificate.canvas.overflow')}
                          >
                            <TriangleAlert />
                            <span class="visually-hidden">
                              {fieldFails(index)
                                ? t('certificate_designs.editor.problems')
                                : t('certificate.canvas.overflow')}
                            </span>
                          </span>
                        {/if}
                      </button>
                      <span class="row-actions">
                        <IconButton
                          icon={ArrowUp}
                          label={t('certificate_designs.editor.move_up')}
                          disabled={index === 0}
                          onclick={() => move(index, index - 1)}
                        />
                        <IconButton
                          icon={ArrowDown}
                          label={t('certificate_designs.editor.move_down')}
                          disabled={index === fields.length - 1}
                          onclick={() => move(index, index + 1)}
                        />
                        <DeleteButton
                          label={t('certificate_designs.editor.remove')}
                          onclick={() => remove(index)}
                        />
                      </span>
                    </li>
                  {/each}
                </ol>
                <div class="add-field">
                  <label>
                    <span>{t('certificate_designs.editor.add_kind')}</span>
                    <select bind:value={addKind}>
                      {#each fieldKinds as kind (kind)}
                        <option value={kind}>{t(`certificate.field.${kind}`)}</option>
                      {/each}
                    </select>
                  </label>
                  {#if addKind === 'image'}
                    <FilePicker
                      label={t('certificate_designs.editor.add_image')}
                      icon={ImagePlus}
                      accept={IMAGE_ACCEPT}
                      disabled={!canAddField(draft.design)}
                      onpick={(files) => void addImage(files[0])}
                    />
                  {:else}
                    <button type="button" disabled={!canAddField(draft.design)} onclick={add}>
                      <Plus />{t('certificate_designs.editor.add')}
                    </button>
                  {/if}
                </div>
                {#if !canAddField(draft.design)}
                  <p class="hint">
                    {t('certificate_designs.editor.fields_full', { max: MAX_FIELDS })}
                  </p>
                {/if}
                {#if fileErrors.add}<p class="error" role="alert">{fileErrors.add}</p>{/if}
              </section>

              <section class="field-form" aria-labelledby="{uid}-field">
                {#if selected === null || field === undefined}
                  <h3 id="{uid}-field" class="subhead">{t('certificate_designs.editor.field')}</h3>
                  <p class="hint">{t('certificate_designs.editor.field_none')}</p>
                {:else}
                  {@const index = selected}
                  {@const current = field}
                  {@const whole = fieldError(index, null)}
                  <h3 id="{uid}-field" class="subhead">
                    {t('certificate_designs.editor.field_title', { name: fieldName(current, t) })}
                  </h3>
                  {#if whole}<p class="error" role="alert">{whole}</p>{/if}
                  <div class="form">
                    <FieldFrame
                      id="{uid}-field-kind"
                      label={t('certificate_designs.editor.kind')}
                      help=""
                      problem={null}
                    >
                      <ChoiceField
                        {t}
                        {language}
                        field={kindDescription}
                        id="{uid}-field-kind"
                        placeholder=""
                        describedBy={undefined}
                        invalid={false}
                        bind:value={
                          () => current.kind,
                          (kind) => changeKind(index, kind as CertificateFieldKind)
                        }
                        ontouch={() => {}}
                      />
                    </FieldFrame>
                    {#each fieldForm(current, draft.design.page, families, t) as group (group.key)}
                      <fieldset class="value-group">
                        <legend>{group.label}</legend>
                        {#each group.fields as described (described.key)}
                          {@render valueControl(index, current, described)}
                        {/each}
                      </fieldset>
                    {/each}
                  </div>
                {/if}
              </section>
            {:else if tab === 'page'}
              <div class="form">
                <FieldFrame
                  id="{uid}-page"
                  label={t('certificate_designs.editor.page')}
                  help=""
                  problem={designError('page')}
                >
                  <ChoiceField
                    {t}
                    {language}
                    field={pageDescription}
                    id="{uid}-page"
                    placeholder=""
                    describedBy={undefined}
                    invalid={designError('page') !== null}
                    bind:value={() => draft.design.page, (page) => setPage(page as CertificatePage)}
                    ontouch={() => {}}
                  />
                </FieldFrame>
                <FieldFrame
                  id="{uid}-paper"
                  label={t('certificate_designs.editor.paper')}
                  help={t('certificate_designs.editor.paper_help')}
                  problem={designError('paper') ??
                    (fieldProblem(paperDescription, draft.design.paper) === null
                      ? null
                      : problemText(
                          t,
                          language,
                          fieldProblem(paperDescription, draft.design.paper)!,
                        ))}
                >
                  <ColorField
                    {t}
                    {language}
                    field={paperDescription}
                    id="{uid}-paper"
                    placeholder=""
                    describedBy="{uid}-paper-help"
                    invalid={designError('paper') !== null}
                    bind:value={
                      () => draft.design.paper, (paper) => setDesign({ ...draft.design, paper })
                    }
                    ontouch={() => {}}
                  />
                </FieldFrame>
                <FieldFrame
                  id="{uid}-background"
                  label={t('certificate_designs.editor.background')}
                  help={t('certificate_designs.editor.background_help', limitParams)}
                  problem={designError('background') ?? fileErrors.background ?? null}
                  group
                >
                  <ImageUpload
                    {t}
                    image={draft.design.background
                      ? fileUrl(draft, draft.design.background.file)
                      : null}
                    fallback={t('certificate_designs.editor.background_none')}
                    chooseLabel={t('certificate_designs.editor.background_choose')}
                    removeLabel={t('certificate_designs.editor.background_remove')}
                    accept={IMAGE_ACCEPT}
                    prepare={prepareImage}
                    onerror={(text) => (fileErrors.background = text)}
                    onpick={(image) => (draft = setBackground(draft, image))}
                    onremove={() => (draft = setBackground(draft, null))}
                  />
                </FieldFrame>
                <FieldFrame
                  id="{uid}-logo"
                  label={t('certificate_designs.editor.logo')}
                  help={t('certificate_designs.editor.logo_help')}
                  problem={designError('logo') ?? fileErrors.logo ?? null}
                  group
                >
                  <ImageUpload
                    {t}
                    image={draft.design.logo ? fileUrl(draft, draft.design.logo) : null}
                    fallback={t('certificate_designs.editor.logo_none')}
                    chooseLabel={t('certificate_designs.editor.logo_choose')}
                    removeLabel={t('certificate_designs.editor.logo_remove')}
                    accept={IMAGE_ACCEPT}
                    prepare={prepareImage}
                    onerror={(text) => (fileErrors.logo = text)}
                    onpick={(image) => (draft = setLogo(draft, image))}
                    onremove={() => (draft = setLogo(draft, null))}
                  />
                </FieldFrame>
              </div>
            {:else}
              <section class="own-fonts" aria-labelledby="{uid}-fonts">
                <h3 id="{uid}-fonts" class="subhead">{t('certificate_designs.editor.fonts')}</h3>
                <p class="hint">{t('certificate_designs.editor.fonts_help')}</p>
                {#if designError('fonts')}
                  <p class="error" role="alert">{designError('fonts')}</p>
                {/if}
                {#if draft.design.fonts.length === 0}
                  <p class="muted">{t('certificate_designs.editor.fonts_none')}</p>
                {/if}
                {#each draft.design.fonts as font, fontIndex (font.family)}
                  {@const problem = fontError(fontIndex)}
                  <fieldset class="own-font">
                    <legend style:font-family="{JSON.stringify(font.family)}, sans-serif">
                      {font.family}
                    </legend>
                    {#each font.files as file, fileIndex (file.file)}
                      {@const id = `${uid}-font-${fontIndex}-${fileIndex}`}
                      <div class="font-file">
                        <code>{fileName(file.file)}</code>
                        <div class="font-values">
                          <label>
                            <span>{t('certificate_designs.editor.font_weight')}</span>
                            <input
                              id="{id}-weight"
                              class="mono"
                              autocomplete="off"
                              value={file.weight ?? ''}
                              aria-describedby="{id}-weight-help"
                              oninput={(event) =>
                                (draft = setFontFile(draft, font.family, fileIndex, {
                                  weight: event.currentTarget.value,
                                }))}
                            />
                          </label>
                          <label>
                            <span>{t('certificate_designs.editor.font_style')}</span>
                            <select
                              value={file.style ?? 'normal'}
                              onchange={(event) =>
                                (draft = setFontFile(draft, font.family, fileIndex, {
                                  style: event.currentTarget.value as 'normal' | 'italic',
                                }))}
                            >
                              <option value="normal">
                                {t('certificate_designs.editor.style.normal')}
                              </option>
                              <option value="italic">
                                {t('certificate_designs.editor.style.italic')}
                              </option>
                            </select>
                          </label>
                          <DeleteButton
                            label={t('certificate_designs.editor.font_remove')}
                            onclick={() => (draft = removeFontFile(draft, font.family, fileIndex))}
                          />
                        </div>
                        <p class="hint" id="{id}-weight-help">
                          {t('certificate_designs.editor.font_weight_help')}
                        </p>
                      </div>
                    {/each}
                    {#if problem}<p class="error" role="alert">{problem}</p>{/if}
                    <div>
                      <FilePicker
                        label={t('certificate_designs.editor.font_add')}
                        icon={FileType}
                        accept={FONT_ACCEPT}
                        onpick={(files) => void addFont(files[0], `font-${fontIndex}`, font.family)}
                      />
                    </div>
                    {#if fileErrors[`font-${fontIndex}`]}
                      <p class="error" role="alert">{fileErrors[`font-${fontIndex}`]}</p>
                    {/if}
                  </fieldset>
                {/each}
                <div>
                  <FilePicker
                    label={t('certificate_designs.editor.font_new')}
                    icon={FileType}
                    accept={FONT_ACCEPT}
                    disabled={draft.design.fonts.length >= MAX_FONTS}
                    onpick={(files) => void addFont(files[0], 'fonts')}
                  />
                </div>
                {#if draft.design.fonts.length >= MAX_FONTS}
                  <p class="hint">
                    {t('certificate_designs.editor.fonts_full', { max: MAX_FONTS })}
                  </p>
                {/if}
                {#if fileErrors.fonts}<p class="error" role="alert">{fileErrors.fonts}</p>{/if}
              </section>
            {/if}
          </div>
        </Tabs>
      </div>
    </div>
  {/if}
</EditorPanel>

<style>
  .certificate-editor {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 24px;
    align-items: start;
  }

  /* The page beside the form where there is room, staying in view while
     the form scrolls. */
  @media (min-width: 1200px) {
    /* The page takes three fifths, or less where it would not fit the
       window's height with what stands below it. */
    .certificate-editor {
      grid-template-columns:
        minmax(0, min(60%, max(480px, (100vh - 180px) * var(--page-ratio))))
        minmax(0, 1fr);
    }

    .certificate-page {
      position: sticky;
      top: 16px;
    }
  }

  .certificate-page,
  .certificate-form,
  .tab-body,
  .field-list,
  .field-form,
  .own-fonts {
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
  ul.warning {
    margin: 0;
  }

  .sample {
    display: flex;
    flex-direction: row;
    flex-wrap: wrap;
    align-items: end;
    gap: 12px 20px;
  }

  .sample label:has(select) {
    flex: 1 1 12em;
  }

  .sample .check {
    flex: none;
    flex-direction: row;
    align-items: center;
    gap: 6px;
  }

  /* The fields in drawing order, the one selected marked. */
  .field-list ol {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 320px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  .field-list li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 2px 4px;
    border-radius: var(--radius, 6px);
  }

  .field-list li.chosen {
    background: var(--row-hover);
  }

  .field-pick {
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

  .field-list li.chosen .field-pick {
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

  .add-field,
  .font-values {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 12px;
  }

  .font-file {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .value-group,
  .own-font {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    align-items: start;
    gap: 12px 16px;
  }

  .own-font {
    grid-template-columns: minmax(0, 1fr);
  }

  .value-group > :global(.labelled:has(textarea)),
  .value-group > :global(.labelled:has(.image-upload)) {
    grid-column: 1 / -1;
  }

  textarea {
    width: 100%;
    box-sizing: border-box;
    resize: vertical;
    font: inherit;
  }

  label .error,
  p.error {
    margin: 0;
    font-weight: normal;
  }
</style>
