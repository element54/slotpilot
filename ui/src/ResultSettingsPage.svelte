<script lang="ts">
  // How saved results are worked out when shown: the threshold above which
  // the consistency rating leaves a lap out as an outlier. It applies to
  // every result, also those saved before. Whether laps driven without a
  // run go into the lap log. And the logo for printouts,
  // printed at the top of results, evenings, series and the sign-up notice
  // and on certificates; without it the track profile's logo is printed,
  // else the display theme's, else SlotPilot's (lib/printLogo.ts).
  // The logo is sent once the page is saved. Administrators only.
  import { untrack } from 'svelte';
  import { appearance } from './lib/appearance/state.svelte';
  import { MAX_OUTLIER_PERCENT, MIN_OUTLIER_PERCENT, type Api, failureText } from './lib/api';
  import { EditorForm } from './lib/editorForm.svelte';
  import { formatLapTime } from './lib/format';
  import type { MessageKey, Params } from './lib/i18n';
  import { keepImage, shownImage, type ImageChange } from './lib/imageChange';
  import {
    outlierPercentValid,
    printedLogo,
    resultSettingsForm,
    saveResultSettings,
    slowestCounted,
  } from './lib/resultSettings';
  import ImageUpload from './ImageUpload.svelte';
  import SettingsForm from './SettingsForm.svelte';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, onloginchange }: Props = $props();

  /** The threshold in percent; `null` until read or while emptied. */
  let percent = $state<number | null>(null);
  /** Whether laps driven without a run go into the lap log. */
  let freeDriving = $state(true);
  /** The logo for printouts as saved and the chosen track profile's logo
   * (addresses, `null`: none), and what the form changes about the first. */
  let savedLogo = $state<string | null>(null);
  let trackLogo = $state<string | null>(null);
  let logo = $state<ImageChange>(keepImage);
  /** Whether a logo chosen is being prepared, so saving waits for it. */
  let preparingLogo = $state(false);
  let logoError = $state<string | null>(null);
  const form = new EditorForm(() => resultSettingsForm(percent, freeDriving, savedLogo, logo));

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);
  const valid = $derived(outlierPercentValid(percent));
  const shownLogo = $derived(shownImage(savedLogo, logo));
  const printed = $derived(printedLogo(shownLogo, trackLogo, appearance.logo('display', 'light')));

  /** Changes the form's logo, letting go of a chosen one's address. */
  function changeLogo(next: ImageChange) {
    const before = untrack(() => logo);
    if (before.kind === 'new') URL.revokeObjectURL(before.url);
    logo = next;
  }

  $effect(() => () => changeLogo(keepImage));

  async function load() {
    const [results, lapLog, print] = await Promise.all([
      api.resultSettings(),
      api.lapLogSettings(),
      api.printSettings(),
    ]);
    percent = results.outlier_percent;
    freeDriving = lapLog.count_free_driving;
    savedLogo = print.logo;
    trackLogo = print.track_logo;
    changeLogo(keepImage);
  }

  async function save() {
    if (!outlierPercentValid(percent) || preparingLogo) return null;
    const saved = await saveResultSettings(api, percent, freeDriving, savedLogo, logo);
    percent = saved.outlierPercent;
    freeDriving = saved.freeDriving;
    if (saved.print !== null) {
      savedLogo = saved.print.logo;
      trackLogo = saved.print.track_logo;
      changeLogo(keepImage);
    }
  }
</script>

<SettingsForm
  {t}
  title={t('result_settings.title')}
  {load}
  onsave={save}
  {failed}
  {form}
  saveDisabled={!valid || preparingLogo}
>
  <label>
    <span>{t('result_settings.outlier_percent')}</span>
    <input
      type="number"
      bind:value={percent}
      min={MIN_OUTLIER_PERCENT}
      max={MAX_OUTLIER_PERCENT}
      step="1"
      required
    />
  </label>
  <p class="hint">
    {t('result_settings.outlier_hint')}
    {#if valid && percent !== null}
      {t('result_settings.outlier_example', {
        median: formatLapTime(8_000),
        slowest: formatLapTime(slowestCounted(8_000, percent)),
      })}
    {/if}
  </p>
  <label class="check">
    <input type="checkbox" bind:checked={freeDriving} />
    {t('result_settings.free_driving')}
  </label>
  <p class="hint">{t('result_settings.free_driving_hint')}</p>
  <fieldset class="plain">
    <legend>{t('result_settings.print_logo')}</legend>
    <ImageUpload
      {t}
      image={shownLogo}
      fallback={t('result_settings.print_logo_none')}
      chooseLabel={t('result_settings.print_logo_choose')}
      removeLabel={t('result_settings.print_logo_remove')}
      onbusy={(busy) => (preparingLogo = busy)}
      onerror={(text) => (logoError = text)}
      onpick={(image) => changeLogo({ kind: 'new', image, url: URL.createObjectURL(image) })}
      onremove={() => changeLogo({ kind: 'remove' })}
    />
    {#if logoError}
      <p class="error" role="alert">{logoError}</p>
    {/if}
    {#if printed.kind !== 'own'}
      <p class="hint printed">
        <img class="thumb" src={printed.url} alt="" />{t(
          `result_settings.print_logo_${printed.kind}`,
        )}
      </p>
    {/if}
    <p class="hint">{t('result_settings.print_logo_hint')}</p>
  </fieldset>
</SettingsForm>

<style>
  /* The logo printed now, small, before the words that say which it is. */
  .printed {
    display: flex;
    align-items: center;
    gap: 10px;
  }
</style>
