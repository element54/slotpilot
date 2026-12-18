<script lang="ts">
  // A described image through ImageUpload: the image shown (the stored
  // one, the one chosen or none), choosing one and removing it. A file
  // chosen is checked (kind and size, never converted or scaled) and kept
  // as a draft with a `blob:` address until the form is saved; the one it
  // replaces is released.
  import ImageUpload from '../ImageUpload.svelte';
  import {
    IMAGE_ACCEPT,
    checkedFile,
    problemText,
    shownFile,
    type FileValue,
    type ImageField,
  } from '../lib/form/described';
  import type { Translate } from '../lib/i18n';

  interface Props {
    t: Translate;
    language: string;
    field: ImageField;
    placeholder: string;
    value: FileValue;
    ontouch: () => void;
  }

  let { t, language, field, placeholder, value = $bindable(), ontouch }: Props = $props();

  let fileError = $state<string | null>(null);

  async function prepare(file: File): Promise<Blob | string> {
    const checked = await checkedFile(field, file);
    return checked instanceof Blob ? checked : problemText(t, language, checked);
  }

  function release() {
    if (value.change.kind === 'new') URL.revokeObjectURL(value.change.url);
  }

  function pick(image: Blob) {
    release();
    value = { saved: value.saved, change: { kind: 'new', image, url: URL.createObjectURL(image) } };
    ontouch();
  }

  function remove() {
    release();
    value = {
      saved: value.saved,
      change: value.saved === null ? { kind: 'keep' } : { kind: 'remove' },
    };
    ontouch();
  }
</script>

<ImageUpload
  {t}
  image={shownFile(value)}
  fallback={placeholder || t('form.image_none')}
  chooseLabel={t('form.image_choose')}
  removeLabel={t('form.image_remove')}
  accept={field.accept ?? IMAGE_ACCEPT}
  {prepare}
  onpick={pick}
  onremove={remove}
  onerror={(text) => (fileError = text)}
/>
{#if fileError}<p class="error" role="alert">{fileError}</p>{/if}

<style>
  p.error {
    margin: 0;
  }
</style>
