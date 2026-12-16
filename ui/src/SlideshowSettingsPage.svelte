<script lang="ts">
  // The slide show of the race views, for race control: which slides it
  // shows in which order, how long each and how long a display waits
  // before the first, and the images of its own (a club logo, sponsors,
  // dates), each a slide. Images are added and removed at once; the rest
  // is saved with its button.
  import { type Api, failureText, type SlideChoice, type SlideImage } from './lib/api';
  import { confirmDialog } from './lib/confirm';
  import { deleteChoice } from './lib/deleteQuestion';
  import type { MessageKey, Params } from './lib/i18n';
  import { moveChoice, SLIDE_SECONDS, slideshowValid, WAIT_SECONDS } from './lib/views/slideshow';
  import IconButton from './IconButton.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import ImageUpload from './ImageUpload.svelte';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Check from '@lucide/svelte/icons/check';
  import Notice from './Notice.svelte';
  import { fail, ok, type Outcome } from './lib/notice';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, onloginchange }: Props = $props();

  let slides = $state<SlideChoice[]>([]);
  let slideSeconds = $state<number | null>(null);
  let waitSeconds = $state<number | null>(null);
  let images = $state<SlideImage[]>([]);
  let loaded = $state(false);
  let busy = $state(false);
  let message = $state<Outcome | null>(null);
  let imageError = $state<string | null>(null);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);
  const valid = $derived(slideshowValid({ slide_s: slideSeconds, wait_s: waitSeconds }));

  async function load() {
    try {
      const show = await api.slideshow();
      slides = show.settings.slides;
      slideSeconds = show.settings.slide_s;
      waitSeconds = show.settings.wait_s;
      images = show.images;
      loaded = true;
    } catch (error) {
      message = fail(failed(error));
    }
  }
  void load();

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const times = { slide_s: slideSeconds, wait_s: waitSeconds };
    if (!slideshowValid(times)) return;
    message = null;
    try {
      const saved = await api.setSlideshowSettings({ slides, ...times });
      slides = saved.slides;
      slideSeconds = saved.slide_s;
      waitSeconds = saved.wait_s;
      message = ok(t('settings.saved'));
    } catch (error) {
      message = fail(failed(error));
    }
  }

  async function removeImage(image: SlideImage) {
    const question = t('slideshow_settings.image_confirm_delete');
    if (!(await confirmDialog(t, question, deleteChoice(t)))) return;
    await changeImages(() => api.deleteSlideshowImage(image.id));
  }

  async function changeImages(change: () => Promise<unknown>) {
    imageError = null;
    busy = true;
    try {
      await change();
      images = (await api.slideshow()).images;
    } catch (error) {
      imageError = failed(error);
    } finally {
      busy = false;
    }
  }
</script>

<form class="panel" onsubmit={save}>
  <h2>{t('slideshow_settings.title')}</h2>
  <p class="muted">{t('slideshow_settings.hint')}</p>
  <ol class="slides">
    {#each slides as choice, index (choice.kind)}
      <li>
        <label class="check">
          <input type="checkbox" bind:checked={choice.on} disabled={!loaded} />
          {t(`slideshow_settings.kind.${choice.kind}`)}
        </label>
        <IconButton
          icon={ArrowUp}
          label={t('slideshow_settings.up')}
          disabled={index === 0}
          onclick={() => (slides = moveChoice(slides, index, -1))}
        />
        <IconButton
          icon={ArrowDown}
          label={t('slideshow_settings.down')}
          disabled={index === slides.length - 1}
          onclick={() => (slides = moveChoice(slides, index, 1))}
        />
      </li>
    {/each}
  </ol>
  <label>
    <span>{t('slideshow_settings.slide_s')}</span>
    <input
      type="number"
      bind:value={slideSeconds}
      min={SLIDE_SECONDS.min}
      max={SLIDE_SECONDS.max}
      step="1"
      required
      disabled={!loaded}
    />
  </label>
  <label>
    <span>{t('slideshow_settings.wait_s')}</span>
    <input
      type="number"
      bind:value={waitSeconds}
      min={WAIT_SECONDS.min}
      max={WAIT_SECONDS.max}
      step="1"
      required
      disabled={!loaded}
    />
  </label>
  <p class="muted">{t('slideshow_settings.display_hint')}</p>
  <Notice notice={message} />
  <div>
    <button class="primary" type="submit" disabled={!loaded || !valid}>
      <Check />{t('action.save')}
    </button>
  </div>
</form>

<section class="panel">
  <h2>{t('slideshow_settings.images')}</h2>
  <p class="muted">{t('slideshow_settings.images_hint')}</p>
  <ul class="images">
    {#each images as image (image.id)}
      <li>
        <div class="image-upload-preview"><img src={image.url} alt="" /></div>
        <DeleteButton
          label={t('slideshow_settings.image_remove')}
          disabled={busy}
          onclick={() => void removeImage(image)}
        />
      </li>
    {/each}
    <li>
      <ImageUpload
        {t}
        image={null}
        fallback={t('slideshow_settings.image_new')}
        chooseLabel={t('slideshow_settings.image_add')}
        removeLabel={t('slideshow_settings.image_remove')}
        disabled={!loaded || busy}
        onbusy={(preparing) => (busy = preparing)}
        onerror={(text) => (imageError = text)}
        onpick={(blob) => void changeImages(() => api.addSlideshowImage(blob))}
      />
    </li>
  </ul>
  {#if imageError}
    <p class="error" role="alert">{imageError}</p>
  {/if}
</section>

<style>
  form,
  section {
    max-width: 640px;
  }

  section {
    margin-top: 24px;
  }

  .muted {
    font-size: var(--text-base);
  }

  .slides {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .slides li {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .slides .check {
    flex: 1;
  }

  .images {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
    align-items: flex-start;
  }

  .images li {
    display: grid;
    gap: 10px;
    justify-items: start;
  }
</style>
