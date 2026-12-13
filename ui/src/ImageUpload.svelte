<script lang="ts">
  // Picks, shows and removes one image (a driver's photo, a car's image):
  // the file chosen is prepared in the browser (HEIC converted, large
  // photos scaled down, SVG drawings sent as they are) and handed to
  // `onpick`. `compact` is the form for table rows: two icon buttons and no
  // preview; otherwise the image (or `fallback`) shows above the buttons.
  import { MAX_PHOTO_BYTES } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { PHOTO_ACCEPT, photoProblemKey, preparePhoto, PhotoProblem } from './lib/photo';
  import IconButton from './IconButton.svelte';
  import ImageOff from '@lucide/svelte/icons/image-off';
  import ImageUp from '@lucide/svelte/icons/image-up';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    /** Where the image is shown from; `null` without one. */
    image: string | null;
    /** What shows instead of an image (not in `compact`). */
    fallback?: string;
    /** Icon buttons only, without the image, for a table row. */
    compact?: boolean;
    chooseLabel: string;
    removeLabel: string;
    /** No new image may be chosen, e.g. while another one is prepared. */
    disabled?: boolean;
    /** The image to send, prepared. */
    onpick: (image: Blob) => void;
    /** Removes the image; without it there is no remove button. */
    onremove?: () => void;
    /** A problem to show (`null` clears it). */
    onerror: (text: string | null) => void;
    /** Called when preparing begins and ends. */
    onbusy?: (busy: boolean) => void;
  }

  let {
    t,
    image,
    fallback = '',
    compact = false,
    chooseLabel,
    removeLabel,
    disabled = false,
    onpick,
    onremove,
    onerror,
    onbusy,
  }: Props = $props();

  let preparing = $state(false);

  async function choose(input: HTMLInputElement) {
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    onerror(null);
    preparing = true;
    onbusy?.(true);
    let prepared: Blob;
    try {
      prepared = await preparePhoto(file);
    } catch (reason) {
      const problem = reason instanceof PhotoProblem ? reason.reason : 'convert_failed';
      onerror(t(photoProblemKey(problem), { mib: MAX_PHOTO_BYTES / 1024 / 1024 }));
      return;
    } finally {
      preparing = false;
      onbusy?.(false);
    }
    onpick(prepared);
  }
</script>

{#snippet chooser()}
  <label class="button" class:icon-only={compact && !preparing} title={chooseLabel}>
    <ImageUp />
    <span class:visually-hidden={compact && !preparing}>
      {preparing ? t('roster.photo_preparing') : chooseLabel}
    </span>
    <input
      type="file"
      accept={PHOTO_ACCEPT}
      hidden
      disabled={disabled || preparing}
      onchange={(event) => void choose(event.currentTarget)}
    />
  </label>
{/snippet}

{#if compact}
  {@render chooser()}
  {#if image && onremove}
    <IconButton icon={ImageOff} label={removeLabel} onclick={onremove} />
  {/if}
{:else}
  <div class="image-upload">
    <div class="image-upload-preview">
      {#if image}
        <img src={image} alt="" />
      {:else}
        <span class="muted">{fallback}</span>
      {/if}
    </div>
    <div class="buttons">
      {@render chooser()}
      {#if image && onremove}
        <button type="button" onclick={onremove}><ImageOff />{removeLabel}</button>
      {/if}
    </div>
  </div>
{/if}
