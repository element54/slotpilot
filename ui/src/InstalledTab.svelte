<script lang="ts">
  // The Installed tab of the extensions page, its first: every package in
  // a table (those in the data folder, then the themes built in) with its
  // name, version, author, what it holds, size, where it comes from (made
  // here, uploaded, built in) and its state (its problem, a package this
  // version does not load, plugins waiting for approval). Uploading,
  // exporting and deleting packages happen here only; deleting asks first
  // and names what goes, and the theme or certificate design in use and
  // the presets showing a view or theme of it that go with it. A click on
  // a row (or its details button) opens a panel below the list with the
  // package's description and parts, each a link to its tab, and for a
  // package with plugins their rights and the approval, given (asking
  // first, PluginApproval.svelte through the page's `askApproval`) or
  // withdrawn here. A part of a package made here is removed there, asking
  // first; the last part only with the package.
  // The logic is in lib/installed.ts.
  import DataTable from './DataTable.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import FilePicker from './FilePicker.svelte';
  import IconButton from './IconButton.svelte';
  import type { Api, Extension, ExtensionPart, Plugin } from './lib/api';
  import { confirmDelete, confirmDialog } from './lib/confirm';
  import { problemText } from './lib/extensions';
  import { formatSize } from './lib/format';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import {
    contentsText,
    deleteDetail,
    mayRemoveParts,
    packageActions,
    packagePlugins,
    partTab,
    removePartQuestion,
    rowKey,
    rowStatus,
    type InstalledRow,
    type InUse,
  } from './lib/installed';
  import { pageUrl, type ExtensionTab } from './lib/menu';
  import { approvalItems } from './lib/plugins';
  import type { Column } from './lib/table';
  import Check from '@lucide/svelte/icons/check';
  import Download from '@lucide/svelte/icons/download';
  import Info from '@lucide/svelte/icons/info';
  import Upload from '@lucide/svelte/icons/upload';
  import X from '@lucide/svelte/icons/x';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    api: Api;
    /** The rows: the packages, then the themes built in. */
    rows: InstalledRow[];
    /** The packages this version does not load (`otherPackages`). */
    others: Extension[];
    /** The plugins, for the rights of a package's plugins. */
    plugins: Plugin[];
    /** What is in use, for the question before deleting. */
    inUse: InUse;
    /** The lists are still being loaded. */
    loading: boolean;
    /** Runs a change, then loads the page's lists again; true if it worked. */
    change: (work: () => Promise<unknown>) => Promise<boolean>;
    /** Says what a change did, above the page. */
    notify: (text: string) => void;
    /** Uploads a package. */
    onupload: (file: File) => void;
    /** A package is being uploaded. */
    uploading: boolean;
    /** Downloads a package. */
    onexport: (id: string) => void;
    /** Shows another tab. */
    ontab: (tab: ExtensionTab) => void;
    /** Asks before the plugins of the package `id` are approved; true on
     * yes. */
    askApproval: (id: string) => Promise<boolean>;
  }

  let {
    t,
    language,
    api,
    rows,
    others,
    plugins,
    inUse,
    loading,
    change,
    notify,
    onupload,
    uploading,
    onexport,
    ontab,
    askApproval,
  }: Props = $props();

  const nameOf = (extension: Extension) => extension.name ?? extension.id;

  const originText = (row: InstalledRow) =>
    t(
      row.builtin
        ? 'installed.origin.builtin'
        : row.extension.own
          ? 'installed.origin.own'
          : 'installed.origin.uploaded',
    );

  function stateText(row: InstalledRow): string {
    const extension = row.extension;
    switch (rowStatus(row, others)) {
      case 'under_builtin':
        return t('installed.under_builtin');
      case 'problem':
        return extension.problem ? problemText(extension.problem, t) : '';
      case 'not_loaded':
        return t('extensions.unsupported');
      case 'unapproved':
        return t('installed.unapproved');
      default:
        return '';
    }
  }

  const columns = $derived<Column<InstalledRow>[]>([
    { id: 'name', label: t('installed.name'), sort: (row) => nameOf(row.extension) },
    { id: 'version', label: t('installed.version'), sort: (row) => row.extension.version },
    { id: 'author', label: t('installed.author'), sort: (row) => row.extension.author },
    {
      id: 'contents',
      label: t('installed.contents'),
      sort: (row) => contentsText(t, row.extension.counts),
    },
    {
      id: 'size',
      label: t('installed.size'),
      numeric: true,
      sort: (row) => (row.builtin ? null : row.extension.size_bytes),
      text: () => '',
    },
    { id: 'origin', label: t('installed.origin'), sort: originText },
    { id: 'state', label: t('installed.state'), sort: (row) => stateText(row) || null },
    { id: 'actions', label: '' },
  ]);

  // The panel below the list: one package's details.
  let open = $state<string | null>(null);
  const shown = $derived(rows.find((row) => rowKey(row) === open) ?? null);
  const shownPlugins = $derived(shown === null ? [] : packagePlugins(shown.extension.id, plugins));

  function toggle(row: InstalledRow) {
    open = open === rowKey(row) ? null : rowKey(row);
  }

  async function remove(extension: Extension) {
    const name = nameOf(extension);
    if (!(await confirmDelete(t, name, deleteDetail(t, extension, inUse)))) return;
    if (await change(() => api.deleteExtension(extension.id))) {
      if (open === extension.id) open = null;
      notify(t('extensions.deleted', { name }));
    }
  }

  /** Removes a part of a package made here, asking first; the last one
   * only with the package. */
  async function removePart(extension: Extension, part: ExtensionPart) {
    const question = removePartQuestion(t, extension, part, inUse);
    if (!(await confirmDialog(t, question.text, question))) return;
    const name = nameOf(extension);
    if (await change(() => api.removeExtensionPart(part.id, question.deletePackage))) {
      if (question.deletePackage) {
        if (open === extension.id) open = null;
        notify(t('extensions.deleted', { name }));
      } else {
        notify(t('installed.removed', { name: part.name, package: name }));
      }
    }
  }

  async function approve(extension: Extension) {
    if (!(await askApproval(extension.id))) return;
    if (await change(() => api.setExtensionApproval(extension.id, true))) {
      notify(t('installed.approved_notice', { name: nameOf(extension) }));
    }
  }

  async function withdraw(extension: Extension) {
    if (await change(() => api.setExtensionApproval(extension.id, false))) {
      notify(t('installed.withdrawn_notice', { name: nameOf(extension) }));
    }
  }

  /** A plain click on a link to a tab shows it in place; one with a key
   * or another button is the browser's. */
  function openTab(event: MouseEvent, tab: ExtensionTab) {
    if (event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) {
      return;
    }
    event.preventDefault();
    ontab(tab);
  }
</script>

<p class="hint installed-hint">{t('installed.hint')}</p>

{#snippet tools()}
  <FilePicker
    label={uploading ? t('extensions.uploading') : t('extensions.upload')}
    icon={Upload}
    accept="application/zip,.zip"
    disabled={uploading}
    onpick={(files) => onupload(files[0])}
  />
{/snippet}

<DataTable
  {rows}
  {columns}
  key={rowKey}
  {t}
  label={t('installed.list')}
  empty={t('installed.none')}
  {loading}
  toolbar={tools}
  rowOpen={toggle}
>
  {#snippet cell(row, column)}
    {@const extension = row.extension}
    {#if column.id === 'name'}
      <strong>{nameOf(extension)}</strong>
      {#if extension.name !== null}
        <span class="cell-detail id"><code>{extension.id}</code></span>
      {/if}
    {:else if column.id === 'version'}
      {extension.version ?? ''}
    {:else if column.id === 'author'}
      {extension.author ?? ''}
    {:else if column.id === 'contents'}
      {contentsText(t, extension.counts)}
    {:else if column.id === 'size'}
      {row.builtin ? '' : formatSize(extension.size_bytes, language)}
    {:else if column.id === 'origin'}
      {originText(row)}
    {:else if column.id === 'state'}
      {@const status = rowStatus(row, others)}
      {#if status === 'unapproved'}
        <span class="state-badge">{stateText(row)}</span>
      {:else if status !== 'ok'}
        <span class="warning">{stateText(row)}</span>
      {/if}
    {:else}
      <div class="row-actions">
        {#each packageActions(row) as action (action)}
          {#if action === 'details'}
            <IconButton icon={Info} label={t('installed.details')} onclick={() => toggle(row)} />
          {:else if action === 'export'}
            <IconButton
              icon={Download}
              label={t('extensions.export')}
              onclick={() => onexport(extension.id)}
            />
          {:else}
            <DeleteButton label={t('extensions.delete')} onclick={() => void remove(extension)} />
          {/if}
        {/each}
      </div>
    {/if}
  {/snippet}
</DataTable>

{#if shown !== null}
  {@const extension = shown.extension}
  <section class="panel wide package-panel" aria-labelledby="package-panel-title">
    <div class="panel-head">
      <h3 id="package-panel-title">
        {t('installed.details_title', { name: nameOf(extension) })}
      </h3>
      <IconButton icon={X} label={t('installed.close')} onclick={() => (open = null)} />
    </div>
    {#if extension.description !== null}
      <p>{extension.description}</p>
    {/if}
    {#if extension.author !== null || extension.api !== null}
      <p class="hint">
        {[
          extension.author === null ? null : t('installed.by', { author: extension.author }),
          extension.api === null ? null : t('installed.interface', { api: extension.api }),
        ]
          .filter((part) => part !== null)
          .join(' · ')}
      </p>
    {/if}
    {#if shown.underBuiltin}
      <p class="warning">{t('installed.under_builtin')}</p>
    {:else if extension.problem}
      <p class="warning">{problemText(extension.problem, t)}</p>
    {/if}

    {#if extension.parts.length > 0}
      <h4>{t('installed.parts')}</h4>
      <dl class="facts">
        {#each extension.parts as part (part.id)}
          <dt>{t(`extensions.kind.${part.kind}`)}</dt>
          <dd>
            {#if extension.problem || shown.underBuiltin}
              {part.name}
            {:else}
              <a
                href={pageUrl('extensions', null, partTab(part.kind))}
                onclick={(event) => openTab(event, partTab(part.kind))}
              >
                {part.name}
              </a>
            {/if}
            <span class="muted"><code>{part.id}</code></span>
            {#if mayRemoveParts(shown)}
              <DeleteButton
                label={t('installed.remove_of', { name: part.name })}
                onclick={() => void removePart(extension, part)}
              />
            {/if}
          </dd>
        {/each}
      </dl>
    {/if}

    {#if extension.counts.plugins > 0 && !extension.problem && !shown.underBuiltin}
      <h4>{t('installed.plugins')}</h4>
      <dl class="facts">
        {#each approvalItems(shownPlugins, language) as item, index (index)}
          <dt>{item.name}</dt>
          <dd>
            {[
              item.views.length > 0 ? t('plugins.views', { names: item.views.join(', ') }) : null,
              item.blocks.length > 0
                ? t('plugins.blocks', { names: item.blocks.join(', ') })
                : null,
              item.role === null
                ? null
                : `${t('plugins.rights')}: ${t(`plugins.role.${item.role}`)}`,
            ]
              .filter((part) => part !== null)
              .join(' · ')}
          </dd>
        {/each}
      </dl>
      <p class={extension.plugins_approved ? 'hint' : 'warning'}>
        {t(extension.plugins_approved ? 'installed.approved' : 'installed.not_approved')}
      </p>
      <div class="buttons">
        {#if extension.plugins_approved}
          <button type="button" onclick={() => void withdraw(extension)}>
            <X />{t('installed.withdraw')}
          </button>
        {:else}
          <button
            type="button"
            class="primary"
            disabled={shownPlugins.length === 0}
            onclick={() => void approve(extension)}
          >
            <Check />{t('installed.approve')}
          </button>
        {/if}
      </div>
    {/if}
  </section>
{/if}

<style>
  .installed-hint {
    margin: 0;
  }

  .package-panel {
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

  .package-panel h3,
  .package-panel h4,
  .package-panel p {
    margin: 0;
  }

  /* An id breaks anywhere, but not into pieces of a few letters. */
  .id {
    min-width: 11em;
  }

  .package-panel code {
    margin-inline-start: 8px;
  }
</style>
