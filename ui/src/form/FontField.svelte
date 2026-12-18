<script lang="ts">
  // A described font: a select of the bundled fonts and the generic
  // families, empty for the default (the placeholder), and, unless `files`
  // is false, an own font file with the name it goes by. A file chosen is
  // checked (kind and size) and kept as a draft with a `blob:` address
  // until the form is saved; the one it replaces is released.
  import FilePicker from '../FilePicker.svelte';
  import { bundledFonts } from '../lib/bundledFonts';
  import {
    FONT_ACCEPT,
    GENERIC_FONT_FAMILIES,
    checkedFile,
    familyFromFileName,
    problemText,
    type FileValue,
    type FontField,
    type FontValue,
  } from '../lib/form/described';
  import type { Translate } from '../lib/i18n';
  import FileType from '@lucide/svelte/icons/file-type';

  interface Props {
    t: Translate;
    language: string;
    field: FontField;
    id: string;
    placeholder: string;
    describedBy: string | undefined;
    invalid: boolean;
    value: FontValue | null;
    ontouch: () => void;
  }

  let {
    t,
    language,
    field,
    id,
    placeholder,
    describedBy,
    invalid,
    value = $bindable(),
    ontouch,
  }: Props = $props();

  /** The select's choice for an own font file. */
  const OWN = '\u0000own';

  /** The own font last set, kept while another family is chosen. */
  let own = $state<FontValue | null>(null);
  let fileError = $state<string | null>(null);

  const choice = $derived(value === null ? '' : value.file !== null ? OWN : value.family);
  const empty = $derived(
    placeholder
      ? t('form.default_is', { value: placeholder })
      : field.required
        ? t('form.choose')
        : t('form.none'),
  );

  function choose(next: string) {
    fileError = null;
    if (value?.file) own = value;
    if (next === '') value = null;
    else if (next === OWN)
      value = own ?? { family: '', file: { saved: null, change: { kind: 'keep' } } };
    else value = { family: next, file: null };
    ontouch();
  }

  /** The name of the file an own font holds. */
  function fileName(file: FileValue): string | null {
    if (file.change.kind === 'new') {
      return file.change.image instanceof File ? file.change.image.name : null;
    }
    if (file.change.kind === 'remove' || file.saved === null) return null;
    return decodeURIComponent(file.saved.split('?')[0].split('/').pop() ?? '');
  }

  async function pick(file: File) {
    if (value === null || value.file === null) return;
    fileError = null;
    const checked = await checkedFile(field, file);
    if (!(checked instanceof Blob)) {
      fileError = problemText(t, language, checked);
      return;
    }
    const before = value.file.change;
    if (before.kind === 'new') URL.revokeObjectURL(before.url);
    value = {
      family: value.family || familyFromFileName(file.name),
      file: {
        saved: value.file.saved,
        change: { kind: 'new', image: checked, url: URL.createObjectURL(checked) },
      },
    };
    ontouch();
  }
</script>

<select
  {id}
  aria-required={field.required || undefined}
  aria-invalid={invalid || undefined}
  aria-describedby={describedBy}
  value={choice}
  onchange={(event) => choose(event.currentTarget.value)}
>
  <option value="">{empty}</option>
  <optgroup label={t('form.font_bundled')}>
    {#each bundledFonts as font (font.family)}
      <option value={font.family}>{font.family}</option>
    {/each}
  </optgroup>
  <optgroup label={t('form.font_generic')}>
    {#each GENERIC_FONT_FAMILIES as family (family)}
      <option value={family}>{family}</option>
    {/each}
  </optgroup>
  {#if field.files !== false}
    <option value={OWN}>{t('form.font_own')}</option>
  {/if}
</select>
{#if value !== null && value.file !== null}
  {@const file = value.file}
  <FilePicker
    label={t('form.font_choose')}
    icon={FileType}
    accept={field.accept ?? FONT_ACCEPT}
    chosen={fileName(file)}
    onpick={(files) => void pick(files[0])}
  />
  {#if fileError}<p class="error" role="alert">{fileError}</p>{/if}
  <label>
    <span>{t('form.font_family')}</span>
    <input
      type="text"
      autocomplete="off"
      spellcheck="false"
      value={value.family}
      oninput={(event) => (value = { family: event.currentTarget.value, file })}
      onblur={ontouch}
    />
  </label>
{/if}

<style>
  p.error {
    margin: 0;
  }
</style>
