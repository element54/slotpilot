<script lang="ts">
  // Deleting a period from the lap log for good, for administrators: it
  // counts what would go and asks, naming what goes and what stays.
  import Notice from './Notice.svelte';
  import { failureText, type Api } from './lib/api';
  import { confirmDialog } from './lib/confirm';
  import { formatNumber } from './lib/format';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { lapPeriod } from './lib/lapLog';
  import { fail, ok, type Outcome } from './lib/notice';
  import Trash from '@lucide/svelte/icons/trash';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    ondeleted: () => void;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, language, ondeleted, onloginchange }: Props = $props();

  let from = $state('');
  let to = $state('');
  let busy = $state(false);
  let notice = $state<Outcome | null>(null);
  const period = $derived(lapPeriod(from, to));

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (period === null || busy) return;
    const chosen = period;
    busy = true;
    notice = null;
    try {
      const { laps, passes, runs } = await api.lapDeletion(chosen);
      if (laps === 0 && passes === 0) {
        notice = ok(t('lap_log.delete.nothing'));
        return;
      }
      const amounts = {
        laps: formatNumber(laps, language),
        runs: formatNumber(runs, language),
        passes: formatNumber(passes, language),
      };
      const sure = await confirmDialog(t, t('lap_log.delete.question', amounts), {
        confirm: t('action.delete'),
        danger: true,
        detail: t('lap_log.delete.detail'),
      });
      if (!sure) return;
      const deleted = await api.deleteLaps(chosen);
      notice = ok(t('lap_log.delete.done', { laps: formatNumber(deleted.laps, language) }));
      ondeleted();
    } catch (problem) {
      notice = fail(failureText(problem, t, onloginchange));
    } finally {
      busy = false;
    }
  }
</script>

<form class="panel settings" onsubmit={submit}>
  <h3>{t('lap_log.delete.title')}</h3>
  <p class="hint">{t('lap_log.delete.hint')}</p>
  <div class="days">
    <label>
      {t('lap_log.delete.from')}
      <input type="date" bind:value={from} max={to || undefined} />
    </label>
    <label>
      {t('lap_log.delete.to')}
      <input type="date" bind:value={to} min={from || undefined} required />
    </label>
  </div>
  <Notice {notice} />
  <div class="buttons">
    <button class="danger" type="submit" disabled={period === null || busy}>
      <Trash />{t('lap_log.delete.action')}
    </button>
  </div>
</form>

<style>
  h3 {
    margin: 0;
  }

  .days {
    display: flex;
    flex-wrap: wrap;
    gap: 12px 16px;
  }
</style>
