<script lang="ts">
  // The extensions page, for administrators, with a tab per thing named in
  // the path. The first, Installed (InstalledTab.svelte), lists every
  // package and is where packages are uploaded (asking before one with the
  // same id is replaced, then offering to approve the plugins it brings),
  // exported and deleted. Then a tab per kind of part this version loads:
  // the themes (ThemesTab.svelte), whose editor (ThemeEditor.svelte) the
  // path opens in the page's place, the certificate designs
  // (CertificatesTab.svelte), whose editor (CertificateEditor.svelte) the
  // path opens the same way, the layouts of race views (LayoutsTab.svelte,
  // which makes and copies them on the tab and then opens their editor,
  // LayoutEditor.svelte, by the path as well), and the plugins
  // (PluginsTab.svelte, with their settings and log on the tab). The
  // plugins of a package are approved together, after the question that
  // names them all, what they bring and that their code runs with the login
  // of whoever looks at it (PluginApproval.svelte), asked here for every
  // tab. The logic is in lib/extensions.ts, lib/installed.ts,
  // lib/blockLayouts/tab.ts and lib/plugins.ts.
  import CertificateEditor from './CertificateEditor.svelte';
  import CertificatesTab from './CertificatesTab.svelte';
  import InstalledTab from './InstalledTab.svelte';
  import LayoutEditor from './LayoutEditor.svelte';
  import LayoutsTab from './LayoutsTab.svelte';
  import Notice from './Notice.svelte';
  import PluginsTab from './PluginsTab.svelte';
  import Tabs from './Tabs.svelte';
  import ThemeEditor from './ThemeEditor.svelte';
  import ThemesTab from './ThemesTab.svelte';
  import {
    loginMayHaveChanged,
    extensionExportUrl,
    type Api,
    type ApprovalWithdrawn,
    type Appearance,
    type CertificateDesignSummary,
    type Extension,
    type Plugin,
    type Preset,
    type ThemeSummary,
  } from './lib/api';
  import { loadLayouts, type ListedLayout } from './lib/blockLayouts/tab';
  import { confirmApproval, confirmDialog } from './lib/confirm';
  import {
    extensionErrorText,
    otherPackages,
    uploadPackage,
    type UploadOutcome,
  } from './lib/extensions';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { installedRows, packagePlugins } from './lib/installed';
  import { ownPackages } from './lib/packageChoice';
  import { ListPage } from './lib/listPage.svelte';
  import { extensionTabs, type Editor, type ExtensionTab } from './lib/menu';
  import { approvalNotice, offerApproval, type SwitchOnOutcome } from './lib/plugins';
  import { downloadUrl } from './lib/transfer';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** The tab shown, as the address names it. */
    tab: ExtensionTab;
    /** Shows another tab, as a new address. */
    ontab: (tab: ExtensionTab) => void;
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
  /** The presets, for those that show a view or theme of a package deleted. */
  let presets = $state<Preset[]>([]);
  let uploading = $state(false);

  const rows = $derived(installedRows(extensions, themes, t));
  /** The packages made here, which a new part can go into. */
  const packages = $derived(ownPackages(extensions));
  const others = $derived(otherPackages(extensions, themes, certificateDesigns, layouts, plugins));
  const inUse = $derived({
    themes: appearance?.chosen ?? { display: null, interface: null },
    certificate: chosenCertificateDesign,
    presets,
  });

  /** The text of a refusal, with the reason, file and value it names. */
  function failed(problem: unknown): string {
    if (loginMayHaveChanged(problem)) onloginchange();
    return extensionErrorText(problem, t);
  }

  const lists = new ListPage(async () => {
    const [list, all, look, designs, printed, own, plugged, saved] = await Promise.all([
      api.extensions(),
      api.themes(),
      api.appearance(),
      api.certificateDesigns(),
      api.certificateSettings(),
      loadLayouts(api),
      api.plugins(),
      api.presets(),
    ]);
    interfaceVersion = list.api;
    extensions = list.extensions;
    themes = all;
    appearance = look;
    certificateDesigns = designs;
    chosenCertificateDesign = printed.design;
    layouts = own;
    plugins = plugged;
    presets = saved;
  }, failed);

  void lists.change();

  /** Asks before the plugins of a package are approved, naming them all
   * and marking what a replaced package asks for beyond its lost
   * approval. */
  function ask(
    extension: Pick<Extension, 'id' | 'name' | 'version'>,
    found: Plugin[],
    withdrawn: ApprovalWithdrawn | null = null,
  ) {
    return confirmApproval(
      t,
      language,
      { name: extension.name ?? extension.id, version: extension.version },
      found,
      withdrawn,
    );
  }

  /** Asks before the plugins of the listed package `id` are approved. */
  function askApproval(id: string): Promise<boolean> {
    const extension = extensions.find((each) => each.id === id) ?? {
      id,
      name: null,
      version: null,
    };
    return ask(extension, packagePlugins(id, plugins));
  }

  function outcomeText(outcome: UploadOutcome, switched: SwitchOnOutcome | null): string {
    if (outcome.kind === 'kept') return t('extensions.kept');
    const name = outcome.extension.name ?? outcome.extension.id;
    const text = t(outcome.kind === 'added' ? 'extensions.added' : 'extensions.replaced', {
      name,
    });
    const notice = approvalNotice(outcome, switched);
    return notice === null ? text : `${text} ${t(notice)}`;
  }

  /** Uploads a package; one with plugins is then offered to be approved,
   * as a step of its own: the package is there even if that fails, which
   * the error then says too. */
  async function upload(file: File) {
    uploading = true;
    try {
      let outcome: UploadOutcome | null = null;
      const uploaded = await lists.change(async () => {
        outcome = await uploadPackage(api, file, () =>
          confirmDialog(t, t('extensions.confirm_replace', { file: file.name }), {
            confirm: t('extensions.replace'),
            detail: t('extensions.replace_detail'),
            danger: true,
          }),
        );
      });
      if (!uploaded || outcome === null) return;
      const done: UploadOutcome = outcome;
      let switched: SwitchOnOutcome | null = null;
      const offered = await lists.change(async () => {
        switched = await offerApproval(api, done, ask);
      });
      const text = outcomeText(done, switched);
      if (offered) lists.notice = text;
      else lists.error = `${text} ${lists.error ?? ''}`.trim();
    } finally {
      uploading = false;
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
    {packages}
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
    {packages}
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
    {packages}
  />
{:else}
  <section class="list-page extensions">
    <h2>{t('extensions.title')}</h2>
    {#if interfaceVersion !== null}
      <p class="hint">{t('extensions.hint', { api: interfaceVersion })}</p>
    {/if}
    <Tabs
      tabs={extensionTabs.map((id) => ({ id, label: t(`extensions.tab.${id}`) }))}
      bind:selected={() => tab, (next) => ontab(next)}
      label={t('extensions.tabs')}
      id="extensions"
    >
      <div class="tab-body">
        {#if tab === 'installed'}
          <InstalledTab
            {api}
            {t}
            {language}
            {rows}
            {others}
            {plugins}
            {inUse}
            loading={!lists.loaded && lists.error === null}
            {change}
            notify={(text) => (lists.notice = text)}
            onupload={(file) => void upload(file)}
            {uploading}
            onexport={exportPackage}
            {ontab}
            {askApproval}
          />
        {:else if tab === 'themes'}
          <ThemesTab
            {api}
            {t}
            {language}
            {themes}
            {appearance}
            loading={!lists.loaded && lists.error === null}
            {change}
            notify={(text) => (lists.notice = text)}
            onappearance={(next) => (appearance = next)}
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
            {onopen}
            {packages}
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
            onedit={(id) => onopen({ kind: 'edit', id })}
            {packages}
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
            {askApproval}
          />
        {/if}
      </div>
    </Tabs>
  </section>
{/if}

<style>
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
