<script lang="ts">
  // Picks, shows and removes one file a record has: an image (a driver's
  // photo, a car's image) or, with `kind` audio, a sound (a winner melody).
  // An image chosen is prepared in the browser (HEIC converted, large
  // photos scaled down, SVG drawings sent as they are), a sound only
  // checked (MP3, Ogg or WAV of at most 2 MB), and handed to `onpick`;
  // `prepare` checks an image in its own way instead (a theme's images are
  // kept as they are).
  // `compact` is the form for table rows: two icon buttons and no preview;
  // otherwise the image or a player to listen to the sound (or `fallback`)
  // shows above the buttons.
  import { MAX_PHOTO_BYTES } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { limitParams } from './lib/limits';
  import { MELODY_ACCEPT, melodyProblem, melodyProblemKey } from './lib/melody';
  import { PHOTO_ACCEPT, photoProblemKey, preparePhoto, PhotoProblem } from './lib/photo';
  import FilePicker from './FilePicker.svelte';
  import IconButton from './IconButton.svelte';
  import ImageOff from '@lucide/svelte/icons/image-off';
  import ImageUp from '@lucide/svelte/icons/image-up';
  import Music from '@lucide/svelte/icons/music';
  import VolumeX from '@lucide/svelte/icons/volume-x';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    /** An image (the default) or a sound. */
    kind?: 'image' | 'audio';
    /** Where the image (or sound) is loaded from; `null` without one. */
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
    /** The kinds of image offered, if not every photo `photo.ts` knows. */
    accept?: string;
    /** On phones, take the photo with this camera. */
    capture?: 'user' | 'environment';
    /** Prepares an image chosen instead of `preparePhoto`: the image to
     * hand on, or the problem to show. */
    prepare?: (file: File) => Promise<Blob | string>;
  }

  let {
    t,
    kind = 'image',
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
    accept,
    capture,
    prepare,
  }: Props = $props();

  let preparing = $state(false);
  const audio = $derived(kind === 'audio');
  const ChooseIcon = $derived(audio ? Music : ImageUp);
  const RemoveIcon = $derived(audio ? VolumeX : ImageOff);

  /** Checks a sound file and hands it on as it is. */
  async function chooseSound(file: File) {
    const problem = await melodyProblem(file);
    if (problem !== null) {
      onerror(t(melodyProblemKey(problem), limitParams));
      return;
    }
    onpick(file);
  }

  /** Prepares an image with the caller's `prepare`. */
  async function chooseOwn(file: File, own: (file: File) => Promise<Blob | string>) {
    preparing = true;
    onbusy?.(true);
    let prepared: Blob | string;
    try {
      prepared = await own(file);
    } finally {
      preparing = false;
      onbusy?.(false);
    }
    if (typeof prepared === 'string') onerror(prepared);
    else onpick(prepared);
  }

  async function choose(file: File) {
    onerror(null);
    if (audio) {
      await chooseSound(file);
      return;
    }
    if (prepare) {
      await chooseOwn(file, prepare);
      return;
    }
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
  <FilePicker
    label={preparing ? t('roster.photo_preparing') : chooseLabel}
    icon={ChooseIcon}
    accept={audio ? MELODY_ACCEPT : (accept ?? PHOTO_ACCEPT)}
    {capture}
    compact={compact && !preparing}
    disabled={disabled || preparing}
    onpick={(files) => void choose(files[0])}
  />
{/snippet}

{#if compact}
  {@render chooser()}
  {#if image && onremove}
    <IconButton icon={RemoveIcon} label={removeLabel} onclick={onremove} />
  {/if}
{:else}
  <div class="image-upload">
    <div class="image-upload-preview" class:audio>
      {#if image && audio}
        <audio controls preload="none" src={image}></audio>
      {:else if image}
        <img src={image} alt="" />
      {:else}
        <span class="muted">{fallback}</span>
      {/if}
    </div>
    <div class="buttons">
      {@render chooser()}
      {#if image && onremove}
        <button type="button" onclick={onremove}><RemoveIcon />{removeLabel}</button>
      {/if}
    </div>
  </div>
{/if}
