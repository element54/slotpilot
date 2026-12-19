<script lang="ts">
  // The plugins tab of the extensions page: the plugins (packages of the
  // kind `plugin`, race views and blocks of their own in JavaScript), each
  // with what it brings, its version and problem, a switch on and off that
  // asks first before switching one on (PluginApproval.svelte, with the
  // hint that its code runs with the login of whoever looks at it), its
  // settings, its log, export and delete (asking first); above the list a
  // button to upload one, which the page then offers to switch on. The
  // settings are a form made from the plugin's description
  // (DescribedForm.svelte) and the log, which asks for new lines every two
  // seconds while it is open, both in a panel below the list, one at a
  // time. A phone only looks: the list, on and off, the log and export,
  // with a hint. The logic is in lib/plugins.ts.
  import DataTable from './DataTable.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import DescribedForm from './DescribedForm.svelte';
  import FilePicker from './FilePicker.svelte';
  import IconButton from './IconButton.svelte';
  import type { Api, Plugin, PluginLogEntry } from './lib/api';
  import { confirmDelete, confirmPlugin } from './lib/confirm';
  import { problemText } from './lib/extensions';
  import { formProblems, formValues, type FormValues } from './lib/form/described';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { EDIT_MIN_WIDTH } from './lib/layoutEditor';
  import {
    LOG_POLL_MS,
    appendLog,
    brought,
    canSwitchOn,
    letRun,
    runs,
    logAfter,
    logPlace,
    mayChangeAt,
    pluginActions,
    settingsForm,
    settingsRefusal,
    settingsToSend,
  } from './lib/plugins';
  import { poll } from './lib/poll';
  import type { Column } from './lib/table';
  import { tick } from 'svelte';
  import Check from '@lucide/svelte/icons/check';
  import Download from '@lucide/svelte/icons/download';
  import ScrollText from '@lucide/svelte/icons/scroll-text';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import Upload from '@lucide/svelte/icons/upload';
  import X from '@lucide/svelte/icons/x';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** The plugins, also those with a problem. */
    plugins: Plugin[];
    /** The lists are still being loaded. */
    loading: boolean;
    /** Runs a change, then loads the page's lists again; true if it worked. */
    change: (work: () => Promise<unknown>) => Promise<boolean>;
    /** Says what a change did, above the page. */
    notify: (text: string) => void;
    /** Downloads a plugin as a package. */
    onexport: (id: string) => void;
    /** Uploads a package, as the page's own button does. */
    onupload: (file: File) => void;
    /** A package is being uploaded. */
    uploading: boolean;
  }

  let { api, t, language, plugins, loading, change, notify, onexport, onupload, uploading }: Props =
    $props();

  let width = $state(window.innerWidth);
  const changing = $derived(mayChangeAt(width));

  const bringsOf = (plugin: Plugin) => brought(plugin, language);

  const stateText = (plugin: Plugin) => (plugin.problem ? problemText(plugin.problem, t) : '');

  const columns = $derived<Column<Plugin>[]>([
    { id: 'name', label: t('plugins.name'), sort: (row) => row.name },
    { id: 'version', label: t('plugins.version'), sort: (row) => row.version },
    { id: 'brings', label: t('plugins.brings') },
    { id: 'enabled', label: t('plugins.enabled'), sort: (row) => (runs(row) ? 1 : 0) },
    { id: 'state', label: t('plugins.state'), sort: (row) => stateText(row) || null },
    { id: 'actions', label: '' },
  ]);

  async function switchPlugin(plugin: Plugin, input: HTMLInputElement) {
    const on = input.checked;
    // Approving a package's plugins is asked for; switching one of an
    // approved package on again is not.
    if (on && !plugin.approved && !(await confirmPlugin(t, language, plugin))) {
      input.checked = false;
      return;
    }
    const work = on
      ? () => letRun(api, plugin, plugins)
      : () => api.setExtensionEnabled(plugin.id, false);
    if (await change(work)) {
      notify(t(on ? 'plugins.switched_on' : 'plugins.switched_off', { name: plugin.name }));
    } else {
      input.checked = runs(plugin);
    }
  }

  /** Deletes the plugin's package, with all its parts. */
  async function remove(plugin: Plugin) {
    if (!(await confirmDelete(t, plugin.name))) return;
    if (await change(() => api.deleteExtension(plugin.package))) {
      notify(t('plugins.deleted', { name: plugin.name }));
    }
  }

  // The panel below the list: a plugin's settings or its log.
  let open = $state<{ kind: 'settings' | 'log'; id: string } | null>(null);
  const shown = $derived(plugins.find((plugin) => plugin.id === open?.id) ?? null);

  // The settings: the values of the form while it is open.
  const description = $derived(shown === null ? [] : settingsForm(shown));
  let values = $state<FormValues>({});
  let showProblems = $state(false);
  let refused = $state<Record<string, string>>({});
  let saving = $state(false);

  function openSettings(plugin: Plugin) {
    values = formValues(settingsForm(plugin), plugin.settings);
    showProblems = false;
    refused = {};
    open = { kind: 'settings', id: plugin.id };
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (shown === null) return;
    const plugin = shown;
    const form = description;
    refused = {};
    if (Object.keys(formProblems(form, values)).length > 0) {
      showProblems = true;
      return;
    }
    saving = true;
    const done = await change(async () => {
      try {
        await api.setPluginSettings(plugin.id, settingsToSend(form, values));
      } catch (error) {
        const refusal = settingsRefusal(error, form, t, language);
        if (refusal !== null) refused = { [refusal.field]: refusal.text };
        throw error;
      }
    });
    saving = false;
    if (done) notify(t('plugins.settings_saved', { name: plugin.name }));
  }

  // The log: the entries so far, with new ones every two seconds.
  let entries = $state<PluginLogEntry[]>([]);
  let logError = $state<string | null>(null);
  let logBox = $state<HTMLElement | null>(null);

  function openLog(plugin: Plugin) {
    open = { kind: 'log', id: plugin.id };
  }

  $effect(() => {
    if (open?.kind !== 'log') return;
    const id = open.id;
    entries = [];
    logError = null;
    return poll(async () => {
      try {
        const fresh = await api.pluginLog(id, logAfter(entries));
        if (open?.id !== id || fresh.length === 0) return;
        const atEnd =
          logBox === null || logBox.scrollTop + logBox.clientHeight >= logBox.scrollHeight - 4;
        entries = appendLog(entries, fresh);
        logError = null;
        if (atEnd) {
          await tick();
          logBox?.scrollTo({ top: logBox.scrollHeight });
        }
      } catch {
        logError = t('api_error.network');
      }
    }, LOG_POLL_MS);
  });

  const timeOf = (at: string) => new Date(at).toLocaleTimeString(language);
</script>

<svelte:window bind:innerWidth={width} />

<div class="plugins-intro">
  <p class="hint">{t('plugins.hint')}</p>
  <p class="hint">{t('plugins.trust')}</p>
  {#if !changing}
    <p class="hint" role="note">{t('plugins.narrow', { width: EDIT_MIN_WIDTH })}</p>
  {/if}
</div>

{#snippet tools()}
  {#if changing}
    <FilePicker
      label={t('plugins.upload')}
      icon={Upload}
      accept="application/zip,.zip"
      disabled={uploading}
      onpick={(files) => onupload(files[0])}
    />
  {/if}
{/snippet}

<DataTable
  rows={plugins}
  {columns}
  key={(row) => row.id}
  {t}
  label={t('plugins.list')}
  empty={t('plugins.none')}
  {loading}
  toolbar={tools}
>
  {#snippet cell(plugin, column)}
    {#if column.id === 'name'}
      <strong>{plugin.name}</strong>
      <span class="cell-detail"><code>{plugin.id}</code></span>
    {:else if column.id === 'version'}
      {plugin.version ?? ''}
    {:else if column.id === 'brings'}
      {@const parts = bringsOf(plugin)}
      {#if parts.views.length > 0}
        <span class="brings">{t('plugins.views', { names: parts.views.join(', ') })}</span>
      {/if}
      {#if parts.blocks.length > 0}
        <span class="brings">{t('plugins.blocks', { names: parts.blocks.join(', ') })}</span>
      {/if}
    {:else if column.id === 'enabled'}
      <input
        type="checkbox"
        role="switch"
        aria-label={t('plugins.enabled_of', { name: plugin.name })}
        checked={runs(plugin)}
        disabled={!runs(plugin) && !canSwitchOn(plugin)}
        onchange={(event) => void switchPlugin(plugin, event.currentTarget)}
      />
    {:else if column.id === 'state'}
      {#if plugin.problem}
        <span class="warning">{stateText(plugin)}</span>
      {/if}
    {:else}
      <div class="row-actions nowrap">
        {#each pluginActions(plugin, width) as action (action)}
          {#if action === 'settings'}
            <IconButton
              icon={SlidersHorizontal}
              label={t('plugins.settings')}
              onclick={() => openSettings(plugin)}
            />
          {:else if action === 'log'}
            <IconButton
              icon={ScrollText}
              label={t('plugins.log')}
              onclick={() => openLog(plugin)}
            />
          {:else if action === 'export'}
            <IconButton
              icon={Download}
              label={t('plugins.export')}
              onclick={() => onexport(plugin.package)}
            />
          {:else}
            <DeleteButton label={t('plugins.delete')} onclick={() => void remove(plugin)} />
          {/if}
        {/each}
      </div>
    {/if}
  {/snippet}
</DataTable>

{#if shown !== null && open?.kind === 'settings' && changing && description.length > 0}
  <section class="panel wide plugin-panel" aria-labelledby="plugin-panel-title">
    <div class="panel-head">
      <h3 id="plugin-panel-title">{t('plugins.settings_title', { name: shown.name })}</h3>
      <IconButton icon={X} label={t('plugins.close')} onclick={() => (open = null)} />
    </div>
    <p class="hint">{t('plugins.settings_hint')}</p>
    <form novalidate onsubmit={(event) => void save(event)}>
      <DescribedForm {t} {language} {description} bind:values {showProblems} errors={refused} />
      <div class="buttons">
        <button type="submit" class="primary" disabled={saving}>
          <Check />{t('action.save')}
        </button>
      </div>
    </form>
  </section>
{:else if shown !== null && open?.kind === 'log'}
  <section class="panel wide plugin-panel" aria-labelledby="plugin-panel-title">
    <div class="panel-head">
      <h3 id="plugin-panel-title">{t('plugins.log_title', { name: shown.name })}</h3>
      <IconButton icon={X} label={t('plugins.close')} onclick={() => (open = null)} />
    </div>
    <p class="hint">{t('plugins.log_hint')}</p>
    {#if logError !== null}
      <p class="error">{logError}</p>
    {/if}
    <div class="log-box" bind:this={logBox}>
      {#each entries as entry (entry.n)}
        {@const place = logPlace(entry)}
        <div class={`log-line level-${entry.level}`}>
          <span class="muted">{timeOf(entry.at)}</span>
          <span class="level">{t(`plugins.level.${entry.level}`)}</span>
          <span class="text">{entry.text}</span>
          {#if place !== null}<span class="muted">({place})</span>{/if}
        </div>
      {:else}
        <p class="muted">{t('plugins.log_empty')}</p>
      {/each}
    </div>
  </section>
{/if}

<style>
  .plugins-intro {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .plugins-intro .hint {
    margin: 0;
  }

  .brings {
    display: block;
  }

  .plugin-panel {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-inline: 0;
  }

  .panel-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .plugin-panel h3,
  .plugin-panel .hint {
    margin: 0;
  }

  .plugin-panel form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .log-line {
    white-space: pre-wrap;
    word-break: break-word;
  }

  .log-line .level {
    font-weight: 600;
  }

  .log-line.level-warn .level {
    color: var(--fuel-low);
  }

  .log-line.level-error .level {
    color: var(--paused-fg);
  }
</style>
