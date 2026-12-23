<script lang="ts">
  // The service page (administrators): how the service runs, its last log
  // lines live, the diagnostics package for a bug report, the check for a new version (UpdateCheck.svelte), and
  // restarting or stopping it. Logic in lib/servicePage.ts.
  import { tick } from 'svelte';
  import { confirmDialog } from './lib/confirm';
  import {
    SERVICE_LOG_URL,
    diagnosticsUrl,
    type Api,
    type ServiceLogLine,
    type ServiceStatus,
    failureText,
  } from './lib/api';
  import { formatSize, formatWhen } from './lib/format';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { poll } from './lib/poll';
  import {
    confirmText,
    formatUptime,
    nextPhase,
    phaseEvent,
    pollInterval,
    restartOverdue,
    type Phase,
    type PhaseEvent,
  } from './lib/servicePage';
  import UpdateCheck from './UpdateCheck.svelte';
  import Download from '@lucide/svelte/icons/download';
  import Power from '@lucide/svelte/icons/power';
  import RotateCw from '@lucide/svelte/icons/rotate-cw';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, language, onloginchange }: Props = $props();

  let status = $state<ServiceStatus | null>(null);
  let lines = $state<ServiceLogLine[]>([]);
  let phase = $state<Phase>({ kind: 'running' });
  let error = $state<string | null>(null);
  let now = $state(Date.now());
  let follow = $state(true);
  // On again with every visit, so that nobody passes names on by accident.
  let replaceNames = $state(true);
  let logBox = $state<HTMLElement | null>(null);

  const changing = $derived(phase.kind === 'restarting' || phase.kind === 'stopping');
  const gone = $derived(changing || phase.kind === 'stopped' || phase.kind === 'unreachable');

  function step(event: PhaseEvent) {
    phase = nextPhase(phase, event);
  }

  async function load() {
    now = Date.now();
    try {
      const [fresh, log] = await Promise.all([api.serviceStatus(), api.serviceLog()]);
      step({ type: 'answered', startedAt: fresh.started_at });
      // While it is going down, the old status stays shown.
      if (phase.kind === 'stopping') return;
      status = fresh;
      error = null;
      const grew = log.at(-1)?.seq !== lines.at(-1)?.seq;
      lines = log;
      if (grew && follow) {
        await tick();
        logBox?.scrollTo({ top: logBox.scrollHeight });
      }
    } catch (reason) {
      const event = phaseEvent(reason);
      if (event) step(event);
      else error = failureText(reason, t, onloginchange);
    }
  }

  $effect(() => poll(load, pollInterval(phase)));

  async function ask(action: 'restart' | 'stop') {
    if (!status) return;
    const busy = status.busy;
    const question = confirmText(action, busy, t);
    const confirm = t(action === 'restart' ? 'service.restart' : 'service.stop');
    if (!(await confirmDialog(t, question, { confirm, danger: true }))) return;
    error = null;
    try {
      if (action === 'restart') {
        await api.restartService();
        step({ type: 'restart', startedAt: status.started_at, at: Date.now() });
      } else {
        await api.stopService();
        step({ type: 'stop' });
      }
    } catch (reason) {
      error = failureText(reason, t, onloginchange);
    }
  }
</script>

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}
{#if phase.kind === 'restarting'}
  <p class="warning" role="status">
    {t(restartOverdue(phase, now) ? 'service.restart_overdue' : 'service.restarting')}
  </p>
{:else if phase.kind === 'stopping'}
  <p class="warning" role="status">{t('service.stopping')}</p>
{:else if phase.kind === 'stopped'}
  <p class="warning" role="status">{t('service.stopped')}</p>
{:else if phase.kind === 'unreachable'}
  <p class="error" role="alert">{t('service.unreachable')}</p>
{:else if phase.kind === 'back'}
  <p class="success" role="status">{t('service.back')}</p>
{/if}

<section class="panel wide">
  <h2>{t('service.status')}</h2>
  {#if status}
    <dl class="facts">
      <dt class="version">{t('service.version')}</dt>
      <UpdateCheck
        {api}
        {t}
        {language}
        label={status.commit ? `${status.version} (${status.commit})` : status.version}
        version={status.version}
        {gone}
        {onloginchange}
      />
      <dt>{t('service.started')}</dt>
      <dd>{formatWhen(status.started_at, language)}</dd>
      <dt>{t('service.uptime')}</dt>
      <dd class="num">{gone ? '–' : formatUptime(status.uptime_s, t)}</dd>
      <dt>{t('service.address')}</dt>
      <dd class="mono">{status.address}</dd>
      <dt>{t('service.data_dir')}</dt>
      <dd class="mono">{status.data_dir}</dd>
      {#if status.log_dir}
        <dt>{t('service.log_dir')}</dt>
        <dd class="mono">{status.log_dir}</dd>
      {/if}
      <dt>{t('service.system')}</dt>
      <dd class="mono">{status.os} · {status.arch}</dd>
      <dt>{t('service.memory')}</dt>
      <dd class="num">
        {status.memory_bytes === null
          ? t('service.unknown')
          : formatSize(status.memory_bytes, language)}
      </dd>
    </dl>
    {#if status.busy && !gone}
      <p class="warning">{t('service.busy')}</p>
    {/if}
  {:else if !gone}
    <p class="muted" role="status">{t('state.loading')}</p>
  {/if}
</section>

<section class="panel wide">
  <h2>{t('service.control')}</h2>
  <p class="hint">{t('service.control_hint')}</p>
  {#if status?.supervised}
    <p class="hint">{t('service.supervised')}</p>
  {/if}
  <div class="buttons">
    <button onclick={() => ask('restart')} disabled={!status || gone}>
      <RotateCw />{t('service.restart')}
    </button>
    <button class="danger" onclick={() => ask('stop')} disabled={!status || gone}>
      <Power />{t('service.stop')}
    </button>
  </div>
</section>

<section class="panel wide">
  <div class="editor-head">
    <h2>{t('service.log')}</h2>
    <label class="check">
      <input type="checkbox" bind:checked={follow} />
      {t('service.follow')}
    </label>
    <a class="button" href={SERVICE_LOG_URL} download>
      <Download />{t('service.download')}
    </a>
  </div>
  <p class="hint">{t('service.log_hint')}</p>
  <div class="log-box" bind:this={logBox}>
    {#each lines as line (line.seq)}
      <div class="log-line">{line.text}</div>
    {:else}
      <p class="muted">{t('service.log_empty')}</p>
    {/each}
  </div>
  <div class="editor-head">
    <h3>{t('service.diagnostics')}</h3>
    <label class="check">
      <input type="checkbox" bind:checked={replaceNames} />
      {t('service.diagnostics_replace')}
    </label>
    <a class="button" href={diagnosticsUrl(replaceNames)} download>
      <Download />{t('service.diagnostics_download')}
    </a>
  </div>
  <p class="hint">{t('service.diagnostics_hint')}</p>
  <p class="hint">{t('service.diagnostics_check')}</p>
</section>

<style>
  section + section {
    margin-top: 16px;
  }

  /* On one line with the version, whose button is taller. */
  dt.version {
    align-self: baseline;
  }

  .editor-head h2,
  .editor-head h3 {
    margin: 0 auto 0 0;
  }

  .log-line {
    white-space: pre-wrap;
    word-break: break-all;
  }
</style>
