<script lang="ts">
  // How saved results are worked out when shown: the threshold above which
  // the consistency rating leaves a lap out as an outlier. It applies to
  // every result, also those saved before. Administrators only.
  import { MAX_OUTLIER_PERCENT, MIN_OUTLIER_PERCENT, type Api, failureText } from './lib/api';
  import { formatLapTime } from './lib/format';
  import type { MessageKey, Params } from './lib/i18n';
  import { outlierPercentValid, slowestCounted } from './lib/resultSettings';
  import Check from '@lucide/svelte/icons/check';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, onloginchange }: Props = $props();

  /** The threshold in percent; `null` until read or while emptied. */
  let percent = $state<number | null>(null);
  let loaded = $state(false);
  let message = $state<{ text: string; ok: boolean } | null>(null);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);
  const valid = $derived(outlierPercentValid(percent));

  async function load() {
    try {
      percent = (await api.resultSettings()).outlier_percent;
      loaded = true;
    } catch (error) {
      message = { text: failed(error), ok: false };
    }
  }
  void load();

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!outlierPercentValid(percent)) return;
    message = null;
    try {
      percent = (await api.setResultSettings({ outlier_percent: percent })).outlier_percent;
      message = { text: t('settings.saved'), ok: true };
    } catch (error) {
      message = { text: failed(error), ok: false };
    }
  }
</script>

<form class="panel" onsubmit={save}>
  <h2>{t('result_settings.title')}</h2>
  <label>
    <span>{t('result_settings.outlier_percent')}</span>
    <input
      type="number"
      bind:value={percent}
      min={MIN_OUTLIER_PERCENT}
      max={MAX_OUTLIER_PERCENT}
      step="1"
      required
      disabled={!loaded}
    />
  </label>
  <p class="muted">
    {t('result_settings.outlier_hint')}
    {#if valid && percent !== null}
      {t('result_settings.outlier_example', {
        median: formatLapTime(8_000),
        slowest: formatLapTime(slowestCounted(8_000, percent)),
      })}
    {/if}
  </p>
  {#if message}
    <p class={message.ok ? 'success' : 'error'} role={message.ok ? 'status' : 'alert'}>
      {message.text}
    </p>
  {/if}
  <div>
    <button class="primary" type="submit" disabled={!loaded || !valid}>
      <Check />{t('action.save')}
    </button>
  </div>
</form>

<style>
  form {
    max-width: 640px;
  }

  .muted {
    font-size: var(--text-base);
  }
</style>
