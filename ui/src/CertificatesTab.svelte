<script lang="ts">
  // The certificates tab of the extensions page: the certificate designs
  // of one's own (packages of the kind `certificate`) with their page,
  // version and problem, which one certificates are printed with, with
  // buttons to make a design, to copy one without a problem and to edit
  // such a one of one's own (CertificateEditor.svelte, opened by the
  // address; export and delete are on the Installed tab); beside the list a
  // small preview of one design without a problem, drawn as printed
  // (certificates/OwnDesign.svelte) with sample data and the logo a
  // certificate would show. Below them the designs built in that are field
  // designs, each drawn the same way, to copy as a design of one's own
  // (lib/certificateDesign/builtinCopy.ts), which then opens in the
  // editor. The logic is in lib/extensions.ts.
  import DataTable from './DataTable.svelte';
  import IconButton from './IconButton.svelte';
  import OwnDesign from './certificates/OwnDesign.svelte';
  import type {
    Api,
    CertificateDesignDetail,
    CertificateDesignSummary,
    PrintSettings,
  } from './lib/api';
  import { builtinFieldDesign, type BuiltinFieldDesignName } from './lib/certificateDesign/builtin';
  import {
    builtinCopyName,
    copyableBuiltins,
    copyBuiltinDesign,
  } from './lib/certificateDesign/builtinCopy';
  import { choosePackage, type PackageOption } from './lib/packageChoice';
  import { designLogo } from './lib/certificateDesign/render';
  import { pageSize } from './lib/certificateDesign/validate';
  import { certificateDesignName, previewDesign, problemText } from './lib/extensions';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { sampleCertificate } from './lib/certificateEditor';
  import { certificateLogos, loadPrintSettings } from './lib/printLogo';
  import { FirstLogo } from './lib/firstLogo.svelte';
  import { appearance } from './lib/appearance/state.svelte';
  import type { Editor } from './lib/menu';
  import type { Column } from './lib/table';
  import Award from '@lucide/svelte/icons/award';
  import Copy from '@lucide/svelte/icons/copy';
  import CopyPlus from '@lucide/svelte/icons/copy-plus';
  import Pencil from '@lucide/svelte/icons/pencil';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** The certificate designs of one's own, as listed. */
    designs: CertificateDesignSummary[];
    /** The design certificates are printed with (a built-in one's name or
     * an own one's id); `null` until loaded. */
    chosen: string | null;
    /** The lists are still being loaded. */
    loading: boolean;
    /** Runs a change, then loads the page's lists again; true if it worked. */
    change: (work: () => Promise<unknown>) => Promise<boolean>;
    /** Says what a change did, above the page. */
    notify: (text: string) => void;
    /** Opens the editor: a new design, or one to edit or copy. */
    onopen: (editor: Editor) => void;
    /** The packages made here, which a copy can go into. */
    packages: PackageOption[];
  }

  let { api, t, language, designs, chosen, loading, change, notify, onopen, packages }: Props =
    $props();

  /** The designs built in to copy, as drawn. */
  const builtins = copyableBuiltins().map((name) => ({ name, detail: builtinFieldDesign(name) }));
  /** A design built in being copied: no second copy meanwhile. */
  let copying = $state(false);

  /** Copies the design built in `name` as a design of one's own, in the
   * package the administrator chooses, then opens it in the editor. */
  async function copyBuiltin(name: BuiltinFieldDesignName) {
    const target = await choosePackage(t, builtinCopyName(t, name), packages);
    if (target === null) return;
    copying = true;
    const made: { detail?: CertificateDesignDetail } = {};
    const done = await change(async () => {
      made.detail = await copyBuiltinDesign(api, name, t, target);
    });
    copying = false;
    if (!done || made.detail === undefined) return;
    notify(t('certificate_designs.made', { name: made.detail.name }));
    onopen({ kind: 'edit', id: made.detail.id });
  }

  // The preview: the design picked, else the one chosen, else the first.
  let picked = $state<string | null>(null);
  const shown = $derived(previewDesign(designs, chosen, picked));
  const usable = $derived(designs.filter((design) => design.problem === undefined));
  /** The design shown, as read; `undefined` while it loads, `null` if it
   * cannot be read. */
  let detail = $state<CertificateDesignDetail | null | undefined>(undefined);

  $effect(() => {
    const id = shown;
    detail = undefined;
    if (id === null) return;
    let current = true;
    api.certificateDesign(id).then(
      (read) => {
        if (current) detail = read;
      },
      () => {
        if (current) detail = null;
      },
    );
    return () => {
      current = false;
    };
  });

  /** Where the logos of printouts are; `null` while not known. */
  let printSettings = $state<PrintSettings | null>(null);
  $effect(() => {
    void loadPrintSettings(api).then((settings) => (printSettings = settings));
  });

  /** The logo the design shown would print: the first that loads of its
   * chain. */
  const logo = new FirstLogo(() =>
    detail
      ? certificateLogos(
          designLogo(detail, location.origin),
          printSettings,
          printSettings?.track_logo ?? null,
          appearance.logo('display', 'light'),
        )
      : [],
  );

  /** The logo the designs built in would print: they have none of their
   * own. */
  const builtinLogo = new FirstLogo(() =>
    certificateLogos(
      null,
      printSettings,
      printSettings?.track_logo ?? null,
      appearance.logo('display', 'light'),
    ),
  );

  /** The winner of a race, as the editor's sample data has it. */
  const sample = $derived(
    sampleCertificate({ kind: 'race', team: false, longName: false }, language, t),
  );
  /** The preview is the page at a quarter of its size. */
  const PREVIEW_SCALE = 1 / 4;
  /** A design built in is shown at a fifth of its size. */
  const BUILTIN_SCALE = 1 / 5;

  const pageText = (design: CertificateDesignSummary) =>
    design.page === undefined ? '' : t(`certificate_designs.page.${design.page}`);

  const stateText = (design: CertificateDesignSummary) =>
    design.problem ? problemText(design.problem, t) : '';

  const columns = $derived<Column<CertificateDesignSummary>[]>([
    { id: 'name', label: t('certificate_designs.name'), sort: (row) => row.name },
    { id: 'id', label: t('certificate_designs.id'), sort: (row) => row.id },
    { id: 'page', label: t('certificate_designs.page'), sort: (row) => pageText(row) || null },
    { id: 'version', label: t('certificate_designs.version'), sort: (row) => row.version },
    {
      id: 'used',
      label: t('certificate_designs.used'),
      sort: (row) => (row.id === chosen ? t('certificate_designs.chosen_badge') : null),
    },
    { id: 'state', label: t('certificate_designs.state'), sort: (row) => stateText(row) || null },
    { id: 'actions', label: '' },
  ]);
</script>

<div class="certificate-intro">
  <p class="hint">{t('certificate_designs.hint')}</p>
  {#if chosen !== null}
    <p class="hint">
      {t('certificate_designs.chosen', { name: certificateDesignName(chosen, designs, t) })}
    </p>
  {/if}
</div>

{#snippet tools()}
  <button class="primary" onclick={() => onopen({ kind: 'new' })}>
    <Award />{t('certificate_designs.new')}
  </button>
{/snippet}

<svelte:head>
  <!-- The bundled fonts certificates may use, as in the print view. -->
  <link rel="stylesheet" href="/fonts/certificates.css" />
</svelte:head>

{#snippet sheet(
  design: CertificateDesignDetail,
  label: string,
  scale: number,
  shownLogo: string | null,
)}
  {@const size = pageSize(design.design.page)}
  <div
    class="sheet"
    style:width="{size.width * scale}mm"
    style:height="{size.height * scale}mm"
    role="img"
    aria-label={label}
  >
    <div class="scaled" style:transform="scale({scale})">
      <OwnDesign
        {design}
        certificate={sample.certificate}
        texts={sample.texts}
        subtitle={sample.subtitle}
        photo={sample.photo}
        carImage={sample.carImage}
        logo={shownLogo}
        {language}
        {t}
      />
    </div>
  </div>
{/snippet}

<div class="certificate-designs">
  <DataTable
    rows={designs}
    {columns}
    key={(row) => row.id}
    {t}
    label={t('certificate_designs.list')}
    empty={t('certificate_designs.none')}
    {loading}
    toolbar={tools}
  >
    {#snippet cell(design, column)}
      {#if column.id === 'name'}
        <strong>{design.name}</strong>
      {:else if column.id === 'id'}
        <code>{design.id}</code>
      {:else if column.id === 'page'}
        {pageText(design)}
      {:else if column.id === 'version'}
        {design.version ?? ''}
      {:else if column.id === 'used'}
        {#if design.id === chosen}
          <span class="state-badge">{t('certificate_designs.chosen_badge')}</span>
        {/if}
      {:else if column.id === 'state'}
        {#if design.problem}
          <span class="warning">{stateText(design)}</span>
        {/if}
      {:else}
        <div class="row-actions">
          {#if !design.problem}
            {#if design.own}
              <IconButton
                icon={Pencil}
                label={t('certificate_designs.edit')}
                onclick={() => onopen({ kind: 'edit', id: design.id })}
              />
            {/if}
            <IconButton
              icon={Copy}
              label={t('certificate_designs.copy')}
              onclick={() => onopen({ kind: 'copy', id: design.id })}
            />
          {/if}
        </div>
      {/if}
    {/snippet}
  </DataTable>

  <section class="panel certificate-preview" aria-labelledby="certificate-preview-title">
    <h3 id="certificate-preview-title">{t('certificate_designs.preview')}</h3>
    {#if shown === null}
      <p class="hint">{t('certificate_designs.preview_none')}</p>
    {:else}
      <p class="hint">{t('certificate_designs.preview_help')}</p>
      <label>
        <span>{t('certificate_designs.preview_design')}</span>
        <select bind:value={() => shown, (id) => (picked = id)}>
          {#each usable as design (design.id)}
            <option value={design.id}>{design.name}</option>
          {/each}
        </select>
      </label>
      {#if detail === undefined}
        <p class="hint">{t('certificate_designs.preview_loading')}</p>
      {:else if detail === null}
        <p class="warning">{t('certificate_designs.preview_failed')}</p>
      {:else}
        <figure class="thumbnail">
          {@render sheet(detail, detail.name, PREVIEW_SCALE, logo.shown)}
          <figcaption>
            <strong>{detail.name}</strong>
            <span class="muted">{t(`certificate_designs.page.${detail.design.page}`)}</span>
          </figcaption>
        </figure>
      {/if}
    {/if}
  </section>
</div>

{#if builtins.length > 0}
  <section class="builtin-designs" aria-labelledby="builtin-designs-title">
    <h3 class="subhead" id="builtin-designs-title">{t('certificate_designs.builtin')}</h3>
    <p class="hint">{t('certificate_designs.builtin_hint')}</p>
    <ul class="builtin-list">
      {#each builtins as builtin (builtin.name)}
        {@const title = t(`certificates.design.${builtin.name}`)}
        <li class="panel builtin">
          {@render sheet(builtin.detail, title, BUILTIN_SCALE, builtinLogo.shown)}
          <strong>{title}</strong>
          {#if builtin.name === chosen}
            <span class="state-badge">{t('certificate_designs.chosen_badge')}</span>
          {/if}
          <IconButton
            icon={CopyPlus}
            label={t('certificate_designs.builtin_copy')}
            disabled={copying}
            onclick={() => void copyBuiltin(builtin.name)}
          />
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .certificate-intro {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  /* The list, and the preview beside it; below it on narrow screens. */
  .certificate-designs {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: start;
    gap: 20px;
  }

  @media (max-width: 960px) {
    .certificate-designs {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .certificate-preview {
    width: 340px;
    min-width: 0;
    max-width: 100%;
    margin-inline: 0;
  }

  .certificate-preview h3 {
    margin: 0;
  }

  .thumbnail {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    margin: 0;
  }

  /* The page made small, as the print view's previews: paper is white
     whatever the colour scheme. */
  .sheet {
    overflow: hidden;
    box-shadow: 0 1px 4px rgb(0 0 0 / 25%);
    background: #fff;
  }

  .scaled {
    width: max-content;
    transform-origin: top left;
    pointer-events: none;
  }

  .builtin-designs {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .builtin-designs .subhead,
  .builtin-designs .hint {
    margin: 0;
  }

  .builtin-list {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .builtin {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    width: max-content;
    margin-inline: 0;
  }

  .thumbnail figcaption {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    text-align: center;
  }
</style>
