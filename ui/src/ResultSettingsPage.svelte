<script lang="ts">
  // How saved results are worked out when shown: the threshold above which
  // the consistency rating leaves a lap out as an outlier. It applies to
  // every result, also those saved before. Administrators only.
  import { MAX_OUTLIER_PERCENT, MIN_OUTLIER_PERCENT, type Api, failureText } from './lib/api';
  import { EditorForm } from './lib/editorForm.svelte';
  import { formatLapTime } from './lib/format';
  import type { MessageKey, Params } from './lib/i18n';
  import { outlierPercentValid, slowestCounted } from './lib/resultSettings';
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
  const form = new EditorForm(() => percent);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);
  const valid = $derived(outlierPercentValid(percent));

  async function load() {
    percent = (await api.resultSettings()).outlier_percent;
  }

  async function save() {
    if (!outlierPercentValid(percent)) return null;
    percent = (await api.setResultSettings({ outlier_percent: percent })).outlier_percent;
  }
</script>

<SettingsForm
  {t}
  title={t('result_settings.title')}
  {load}
  onsave={save}
  {failed}
  {form}
  saveDisabled={!valid}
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
</SettingsForm>
