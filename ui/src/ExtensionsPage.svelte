<script lang="ts">
  // The extensions, for administrators: uploading a package (asking before
  // one with the same id is replaced), the packages this version does not
  // load ("Other packages", with export and delete), and a tab per kind of
  // extension it loads, named in the path: the themes (ThemesTab.svelte),
  // whose editor (ThemeEditor.svelte) the path opens in the page's place,
  // the certificate designs (CertificatesTab.svelte), whose editor
  // (CertificateEditor.svelte) the path opens the same way, and the layouts
  // of race views (LayoutsTab.svelte, which makes and copies them on the
  // tab and then opens their editor, LayoutEditor.svelte, by the path as
  // well), and the plugins (PluginsTab.svelte, with their settings and
  // log on the tab). A plugin just uploaded is offered to be switched on,
  // after the question that says what it brings and that its code runs
  // with the login of whoever looks at it (PluginApproval.svelte). The
  // logic is in lib/extensions.ts, lib/blockLayouts/tab.ts and
  // lib/plugins.ts.
  import CertificateEditor from './CertificateEditor.svelte';
  import CertificatesTab from './CertificatesTab.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import FilePicker from './FilePicker.svelte';
  import IconButton from './IconButton.svelte';
  import LayoutEditor from './LayoutEditor.svelte';
  import LayoutsTab from './LayoutsTab.svelte';
  import Notice from './Notice.svelte';
  import PluginsTab from './PluginsTab.svelte';
  import Tabs from './Tabs.svelte';
  import ThemeEditor from './ThemeEditor.svelte';
  import ThemesTab from './ThemesTab.svelte';
  import {
    ApiError,
    extensionExportUrl,
    type Api,
    type Appearance,
    type CertificateDesignSummary,
    type Extension,
    type Plugin,
    type ThemeSummary,
  } from './lib/api';
  import { loadLayouts, type ListedLayout } from './lib/blockLayouts/tab';
  import { confirmDelete, confirmDialog, confirmPlugin } from './lib/confirm';
  import {
    extensionErrorText,
    otherPackages,
    partKinds,
    problemText,
    uploadPackage,
    type UploadOutcome,
  } from './lib/extensions';
  import { formatSize } from './lib/format';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { ListPage } from './lib/listPage.svelte';
  import { extensionTabs, type Editor, type Tab } from './lib/menu';
  import { offerToSwitchOn, uploadedPlugin, type SwitchOnOutcome } from './lib/plugins';
  import { downloadUrl } from './lib/transfer';
  import Download from '@lucide/svelte/icons/download';
  import Upload from '@lucide/svelte/icons/upload';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** The tab shown, as the address names it. */
    tab: Tab;
    /** Shows another tab, as a new address. */
    ontab: (tab: Tab) => void;
    /** The form of the tab the address names (`null`: its list). */
    editor: Editor | null;
    /** Opens a form of the tab, as a new address. */
    onopen: (editor: Editor) => void;
    /** Goes back to the tab's list. */
    onclose: () => void;
    /** The active track profile, whose logo a theme may take. */
    track: { id: string; logo: string | null } | null;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, language, tab, ontab, editor, onopen, onclose, track, onloginchange }: Props =
    $props();

  /** The extension interface this SlotPilot loads packages for. */
  let interfaceVersion = $state<number | null>(null);
  let extensions = $state<Extension[]>([]);
  let themes = $state<ThemeSummary[]>([]);
  let appearance = $state<Appearance | null>(null);
  let certificateDesigns = $state<CertificateDesignSummary[]>([]);
  /** The design certificates are printed with; `null` until loaded. */
  let chosenCertificateDesign = $state<string | null>(null);
  let layouts = $state<ListedLayout[]>([]);
  let plugins = $state<Plugin[]>([]);
  let uploading = $state(false);

  const others = $derived(otherPackages(extensions, themes, certificateDesigns, layouts, plugins));

  /** The text of a refusal, with the reason, file and value it names. */
  function failed(problem: unknown): string {
    if (problem instanceof ApiError && problem.code === 'unauthorized') onloginchange();
    return extensionErrorText(problem, t);
  }

  const lists = new ListPage(async () => {
    const [list, all, look, designs, printed, own, plugged] = await Promise.all([
      api.extensions(),
      api.themes(),
      api.appearance(),
      api.certificateDesigns(),
      api.certificateSettings(),
      loadLayouts(api),
      api.plugins(),
    ]);
    interfaceVersion = list.api;
    extensions = list.extensions;
    themes = all;
    appearance = look;
    certificateDesigns = designs;
    chosenCertificateDesign = printed.design;
    layouts = own;
    plugins = plugged;
  }, failed);

  void lists.change();

  function outcomeText(outcome: UploadOutcome, switched: SwitchOnOutcome | null): string {
    if (outcome.kind === 'kept') return t('extensions.kept');
    const name = outcome.extension.name ?? outcome.extension.id;
    const text = t(outcome.kind === 'added' ? 'extensions.added' : 'extensions.replaced', {
      name,
    });
    if (switched === 'on' || switched === 'already') return `${text} ${t('plugins.uploaded_on')}`;
    if (switched === 'off') return `${text} ${t('plugins.uploaded_off')}`;
    return text;
  }

  /** Uploads a package; a plugin is then shown on its tab and offered to
   * be switched on. */
  async function upload(file: File) {
    uploading = true;
    const answer: { outcome?: UploadOutcome; switched?: SwitchOnOutcome } = {};
    const done = await lists.change(async () => {
      answer.outcome = await uploadPackage(api, file, () =>
        confirmDialog(t, t('extensions.confirm_replace', { file: file.name }), {
          confirm: t('extensions.replace'),
          detail: t('extensions.replace_detail'),
          danger: true,
        }),
      );
      const plugin = uploadedPlugin(answer.outcome);
      if (plugin === null) return;
      if (tab !== 'plugins') ontab('plugins');
      answer.switched = await offerToSwitchOn(api, plugin, (found) =>
        confirmPlugin(t, language, found),
      );
    });
    uploading = false;
    if (done && answer.outcome !== undefined) {
      lists.notice = outcomeText(answer.outcome, answer.switched ?? null);
    }
  }

  async function remove(extension: Extension) {
    const name = extension.name ?? extension.id;
    if (!(await confirmDelete(t, name))) return;
    if (await lists.change(() => api.deleteExtension(extension.id))) {
      lists.notice = t('extensions.deleted', { name });
    }
  }

  function exportPackage(id: string) {
    // The service names the file.
    downloadUrl(extensionExportUrl(id), '');
  }

  /** Runs a change of a tab, then loads the lists again. */
  function change(work: () => Promise<unknown>): Promise<boolean> {
    return lists.change(work);
  }
</script>

<Notice notice={lists.message} overEditor={editor !== null && 'wide'} />

{#if editor !== null && tab === 'themes'}
  <ThemeEditor
    {api}
    {t}
    {language}
    {editor}
    {track}
    {change}
    {failed}
    onerror={(text) => (lists.error = text)}
    notify={(text) => (lists.notice = text)}
    onback={onclose}
  />
{:else if editor !== null && tab === 'certificates'}
  <CertificateEditor
    {api}
    {t}
    {language}
    {editor}
    {change}
    {failed}
    onerror={(text) => (lists.error = text)}
    notify={(text) => (lists.notice = text)}
    onback={onclose}
  />
{:else if editor !== null && tab === 'layouts'}
  <LayoutEditor
    {api}
    {t}
    {language}
    {editor}
    {change}
    {failed}
    onerror={(text) => (lists.error = text)}
    notify={(text) => (lists.notice = text)}
    onback={onclose}
  />
{:else}
  <section class="list-page extensions">
    <h2>{t('extensions.title')}</h2>
    {#if interfaceVersion !== null}
      <p class="hint">{t('extensions.hint', { api: interfaceVersion })}</p>
    {/if}
    <div>
      <FilePicker
        label={uploading ? t('extensions.uploading') : t('extensions.upload')}
        icon={Upload}
        accept="application/zip,.zip"
        disabled={uploading}
        onpick={(files) => void upload(files[0])}
      />
    </div>

    {#if others.length > 0}
      <section class="others">
        <h3 class="subhead">{t('extensions.other')}</h3>
        <p class="hint">{t('extensions.other_hint')}</p>
        <div class="table-frame compact">
          <table>
            <thead>
              <tr>
                <th>{t('extensions.package')}</th>
                <th>{t('extensions.kind')}</th>
                <th>{t('extensions.version')}</th>
                <th class="num">{t('extensions.api')}</th>
                <th class="num">{t('extensions.size')}</th>
                <th>{t('extensions.why')}</th>
                <th><span class="visually-hidden">{t('extensions.export')}</span></th>
              </tr>
            </thead>
            <tbody>
              {#each others as extension (extension.id)}
                <tr>
                  <td>
                    <strong>{extension.name ?? extension.id}</strong>
                    {#if extension.name !== null}
                      <span class="cell-detail"><code>{extension.id}</code></span>
                    {/if}
                  </td>
                  <td>
                    {extension.parts.length === 0
                      ? t('extensions.kind_unknown')
                      : partKinds(extension)
                          .map((kind) => t(`extensions.kind.${kind}`))
                          .join(', ')}
                  </td>
                  <td>{extension.version ?? ''}</td>
                  <td class="num">{extension.api ?? ''}</td>
                  <td class="num">{formatSize(extension.size_bytes, language)}</td>
                  <td>
                    {extension.problem
                      ? problemText(extension.problem, t)
                      : t('extensions.unsupported')}
                  </td>
                  <td>
                    <div class="row-actions nowrap">
                      <IconButton
                        icon={Download}
                        label={t('extensions.export')}
                        onclick={() => exportPackage(extension.id)}
                      />
                      <DeleteButton
                        label={t('extensions.delete')}
                        onclick={() => void remove(extension)}
                      />
                    </div>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </section>
    {/if}

    <Tabs
      tabs={extensionTabs.map((id) => ({ id, label: t(`extensions.tab.${id}`) }))}
      bind:selected={() => tab, (next) => ontab(next)}
      label={t('extensions.tabs')}
      id="extensions"
    >
      <div class="tab-body">
        {#if tab === 'themes'}
          <ThemesTab
            {api}
            {t}
            {language}
            {themes}
            {appearance}
            loading={!lists.loaded && lists.error === null}
            {change}
            {failed}
            notify={(text) => (lists.notice = text)}
            onappearance={(next) => (appearance = next)}
            onexport={exportPackage}
            {onopen}
          />
        {:else if tab === 'certificates'}
          <CertificatesTab
            {api}
            {t}
            {language}
            designs={certificateDesigns}
            chosen={chosenCertificateDesign}
            loading={!lists.loaded && lists.error === null}
            {change}
            notify={(text) => (lists.notice = text)}
            onexport={exportPackage}
            {onopen}
          />
        {:else if tab === 'layouts'}
          <LayoutsTab
            {api}
            {t}
            {language}
            {layouts}
            loading={!lists.loaded && lists.error === null}
            {change}
            notify={(text) => (lists.notice = text)}
            onexport={exportPackage}
            onedit={(id) => onopen({ kind: 'edit', id })}
          />
        {:else if tab === 'plugins'}
          <PluginsTab
            {api}
            {t}
            {language}
            {plugins}
            loading={!lists.loaded && lists.error === null}
            {change}
            notify={(text) => (lists.notice = text)}
            onexport={exportPackage}
            onupload={(file) => void upload(file)}
            {uploading}
          />
        {/if}
      </div>
    </Tabs>
  </section>
{/if}

<style>
  .others {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .others .subhead,
  .others .hint {
    margin: 0;
  }

  .tab-body {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding-top: 16px;
  }

  /* The choice per area at the start of the tab, as the list below it,
     not centred. */
  .tab-body > :global(.panel.settings) {
    margin-inline: 0;
  }
</style>
