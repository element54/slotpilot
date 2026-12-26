<script lang="ts">
  import { limits } from './lib/limits';
  // The print view of certificates, of a saved result, a race evening or
  // a series: one A4 page per driver or team, the design chosen from small
  // previews (the five built in, then the designs of one's own by name),
  // the texts filled in, and the entrants to print ticked. Printing and PDF
  // go through the browser; only the pages are printed, upright or on
  // their side as the design is. The logo is the first that loads of the
  // design's own, the logo for printouts, the track profile's, the light
  // logo of the display's theme and SlotPilot's (`lib/printLogo.ts`).

  import type {
    Api,
    CertificateDesignDetail,
    CertificateDesignSummary,
    CertificateTexts,
    PrintSettings,
    Role,
  } from './lib/api';
  import { designLogo } from './lib/certificateDesign/render';
  import { pageSize } from './lib/certificateDesign/validate';
  import {
    carImageUrl,
    chosenDesign,
    designChoices,
    designs,
    driverPhotoUrl,
    freshImageUrl,
    imagesOf,
    pageCss,
    pageOf,
    previewSize,
    sheetScale,
    type Certificate,
    type DesignChoice,
  } from './lib/certificates';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { can } from './lib/permissions';
  import { certificateLogos, loadPrintSettings, loadedLogo } from './lib/printLogo';
  import { appearance } from './lib/appearance/state.svelte';
  import CertificateSheet from './certificates/Certificate.svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Printer from '@lucide/svelte/icons/printer';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    role: Role | null;
    /** What the certificates are of, after the page's title. */
    title: string;
    certificates: Certificate[];
    /** The entrants ticked at first, by their certificate's index; again
     * when `key` changes. */
    podium: () => Set<number>;
    key: string | number;
    texts: CertificateTexts;
    subtitle: string;
    /** The address of the track logo, if any, that comes after the logo
     * for printouts: that of a saved result's own track profile, else the
     * chosen one's (`printTrackLogo`). */
    trackLogo: string | null;
    /** Keeps the texts as typed (a text field was left). */
    onkeep: () => void;
    /** Goes back to the texts filled in. */
    onreset: () => void;
    resetDisabled: boolean;
    /** A line under the texts, e.g. whether they were kept. */
    hint: string;
    onback: () => void;
    onfailed: (problem: unknown) => void;
  }

  let {
    api,
    t,
    language,
    role,
    title,
    certificates,
    podium,
    key,
    texts = $bindable(),
    subtitle,
    trackLogo,
    onkeep,
    onreset,
    resetDisabled,
    hint,
    onback,
    onfailed,
  }: Props = $props();

  const mayEdit = $derived(can(role, 'edit_certificates'));

  // The designs of one's own, each offered once it is read in full; one
  // with a problem, or that cannot be read (gone meanwhile), is not.
  let summaries = $state<CertificateDesignSummary[]>([]);
  let details = $state(new Map<string, CertificateDesignDetail>());
  $effect(() => {
    api
      .certificateDesigns()
      .then((list) => {
        summaries = list;
        for (const { id, problem } of list) {
          if (problem) continue;
          api
            .certificateDesign(id)
            .then((detail) => (details = new Map(details).set(id, detail)))
            .catch(() => {
              // Not offered.
            });
        }
      })
      .catch(() => {
        // Only the designs built in.
      });
  });
  const choices = $derived(
    designChoices(
      designs,
      summaries.filter(({ id }) => details.has(id)),
      language,
    ),
  );

  // The design printed last, as the service remembers it (the classic one
  // until it says, or while a design of one's own it names is not offered),
  // unless another is chosen here.
  let remembered = $state('classic');
  let picked = $state<string | null>(null);
  $effect(() => {
    api
      .certificateSettings()
      .then((settings) => (remembered = settings.design))
      .catch(() => {
        // Keep the classic design.
      });
  });
  const design = $derived(chosenDesign(picked ?? remembered, choices));
  const page = $derived(pageOf(design, choices));
  const sheet = $derived(pageSize(page));

  /** The room for the sheets on the screen, once known: a wider sheet is
   * shown smaller. Printing takes no notice of it. */
  let room = $state(0);
  const scale = $derived(sheetScale(sheet, room));

  function choose(next: string) {
    picked = next;
    if (mayEdit) api.setCertificateSettings({ design: next }).catch(onfailed);
  }

  const ownOf = (id: string) => details.get(id) ?? null;
  const designName = (choice: DesignChoice) =>
    choice.kind === 'own' ? choice.name : t(`certificates.design.${choice.id}`);

  let chosen = $state(new Set<number>());
  let chosenFor: string | number | null = null;
  $effect(() => {
    if (chosenFor === key) return;
    chosenFor = key;
    chosen = podium();
  });
  const printed = $derived(certificates.filter((certificate) => chosen.has(certificate.index)));
  const sample = $derived(printed[0] ?? certificates[0]);

  function toggle(index: number, on: boolean) {
    const next = new Set(chosen);
    if (on) next.add(index);
    else next.delete(index);
    chosen = next;
  }

  // The logos of each design in turn, once it is known whether there is a
  // logo for printouts (`null` when the service cannot say: then the
  // track's first).
  let printSettings = $state<PrintSettings | null | undefined>(undefined);
  $effect(() => {
    void loadPrintSettings(api).then((settings) => (printSettings = settings));
  });
  const logosOf = (id: string): string[] => {
    if (printSettings === undefined) return [];
    const own = ownOf(id);
    return certificateLogos(
      own === null ? null : designLogo(own, location.origin),
      printSettings,
      trackLogo,
      appearance.logo('display', 'light'),
    );
  };

  // The images that exist now, by their address; one that is gone, or
  // whose driver, car or track is, gets none and the design leaves it out
  // (a logo gives way to the next of its chain).
  // Loaded anew each time the print view opens, past the browser's cache,
  // which would keep an image replaced since; each address once.
  const opened = Date.now();
  const requested = new Set<string>();
  let images = $state(new Map<string, string>());
  let failed = $state<ReadonlySet<string>>(new Set());
  $effect(() => {
    const logos = choices.flatMap((choice) => logosOf(choice.id));
    for (const address of imagesOf(certificates, ...logos)) {
      if (requested.has(address)) continue;
      requested.add(address);
      const image = new Image();
      const url = freshImageUrl(address, opened);
      image.onload = () => (images = new Map(images).set(address, url));
      image.onerror = () => (failed = new Set(failed).add(address));
      image.src = url;
    }
  });
  const shown = (address: string | null) =>
    address === null ? null : (images.get(address) ?? null);
  const imageProps = ({ photoDriver, photoCar }: Certificate, design: string) => ({
    photo: shown(photoDriver === null ? null : driverPhotoUrl(photoDriver)),
    carImage: shown(photoCar === null ? null : carImageUrl(photoCar)),
    logo: loadedLogo(logosOf(design), images, failed),
  });
</script>

<svelte:head>
  <link rel="stylesheet" href="/fonts/certificates.css" />
  <!-- Only while the certificates are shown: each one an A4 page of its
       own, upright or on its side as the design is, without margins, and
       nothing else printed. -->
  {@html `<style>
    ${pageCss(page)}
    @media print {
      html, body { margin: 0 !important; padding: 0 !important; background: #fff !important; }
      main { padding: 0 !important; margin: 0 !important; gap: 0 !important; max-width: none !important; }
    }
  </style>`}
</svelte:head>

<section class="certificates">
  <div class="no-print controls">
    <div class="actions">
      <button onclick={onback}><ArrowLeft />{t('certificates.back')}</button>
      <button class="primary" disabled={printed.length === 0} onclick={() => window.print()}>
        <Printer />{t('certificates.print')}
      </button>
      <span class="muted">{t('certificates.count', { count: printed.length })}</span>
    </div>
    <h2>{t('certificates.title')} · {title}</h2>

    <fieldset class="plain">
      <legend>{t('certificates.design')}</legend>
      <div class="designs">
        {#each choices as option (option.id)}
          {@const tile = previewSize(option.page)}
          {@const full = pageSize(option.page)}
          <label
            class="design"
            class:chosen={design === option.id}
            title={option.kind === 'own'
              ? t(
                  option.page === 'landscape'
                    ? 'certificates.own_landscape'
                    : 'certificates.own_portrait',
                )
              : undefined}
          >
            <input
              class="visually-hidden"
              type="radio"
              name="certificate-design"
              value={option.id}
              checked={design === option.id}
              onchange={() => choose(option.id)}
            />
            <span
              class="preview"
              style="width: {tile.width}mm; height: {tile.height}mm;"
              aria-hidden="true"
            >
              {#if sample}
                <span class="scaled" style="width: {full.width}mm; height: {full.height}mm;">
                  <CertificateSheet
                    design={option.id}
                    own={ownOf(option.id)}
                    certificate={sample}
                    {texts}
                    {subtitle}
                    {...imageProps(sample, option.id)}
                    {language}
                    {t}
                  />
                </span>
              {/if}
            </span>
            <span class="name">{designName(option)}</span>
          </label>
        {/each}
      </div>
    </fieldset>

    <div class="columns">
      <fieldset class="form">
        <legend>{t('certificates.texts')}</legend>
        <div class="pair">
          <label>
            {t('certificates.event')}
            <input
              bind:value={texts.event}
              maxlength={limits.certificate_print_text_chars}
              onchange={onkeep}
            />
          </label>
          <label>
            {t('certificates.location')}
            <input
              bind:value={texts.location}
              maxlength={limits.certificate_print_text_chars}
              onchange={onkeep}
            />
          </label>
        </div>
        <div class="pair">
          <label>
            {t('certificates.date')}
            <input
              bind:value={texts.date}
              maxlength={limits.certificate_print_text_chars}
              onchange={onkeep}
            />
          </label>
          <label>
            {t('certificates.signature')}
            <input
              bind:value={texts.signature}
              maxlength={limits.certificate_print_text_chars}
              onchange={onkeep}
            />
          </label>
        </div>
        <div class="buttons">
          <button onclick={onreset} disabled={resetDisabled}>
            <RotateCcw />{t('certificates.reset')}
          </button>
        </div>
        <p class="hint">{hint}</p>
      </fieldset>

      <fieldset>
        <legend>{t('certificates.entrants')}</legend>
        <div class="buttons">
          <button onclick={() => (chosen = new Set(certificates.map((c) => c.index)))}>
            {t('certificates.all')}
          </button>
          <button onclick={() => (chosen = podium())}>
            {t('certificates.podium')}
          </button>
          <button onclick={() => (chosen = new Set())}>{t('certificates.none')}</button>
        </div>
        <div class="entrants">
          {#each certificates as certificate (certificate.index)}
            <label class="check">
              <input
                type="checkbox"
                checked={chosen.has(certificate.index)}
                onchange={(event) => toggle(certificate.index, event.currentTarget.checked)}
              />
              <span class="num">{certificate.place}.</span>
              {certificate.name}
            </label>
          {/each}
        </div>
      </fieldset>
    </div>

    {#if printed.length === 0}
      <p class="muted">{t('certificates.empty')}</p>
    {/if}
  </div>

  <div
    class="sheets"
    bind:clientWidth={room}
    style:--sheet-width="{sheet.width}mm"
    style:--sheet-height="{sheet.height}mm"
    style:--sheet-scale={scale}
  >
    {#each printed as certificate (certificate.index)}
      <div class="sheet">
        <div class="sheet-page">
          <CertificateSheet
            {design}
            own={ownOf(design)}
            {certificate}
            {texts}
            {subtitle}
            {...imageProps(certificate, design)}
            {language}
            {t}
          />
        </div>
      </div>
    {/each}
  </div>
</section>

<style>
  .certificates {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .controls {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .controls h2 {
    margin: 0;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }

  .designs {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
  }

  .design {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 6px;
    border-radius: 10px;
    cursor: pointer;
    outline: 1px solid var(--border);
  }

  .design.chosen {
    outline: 2px solid var(--accent);
  }

  .design:focus-within {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  /* A4 at a sixth of its size: 35 × 49.5 mm, on its side 49.5 × 35 mm
     (set from the design's page). */
  .preview {
    display: block;
    overflow: hidden;
    box-shadow: 0 1px 4px rgb(0 0 0 / 25%);
    background: #fff;
  }

  .scaled {
    display: block;
    transform: scale(calc(1 / 6));
    transform-origin: top left;
    pointer-events: none;
  }

  .columns {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(320px, 100%), 1fr));
    gap: 16px;
    align-items: start;
  }

  .entrants {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 16rem;
    overflow-y: auto;
  }

  .sheets {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 24px;
  }

  /* On the screen no wider than the window: drawn at its full size and
     scaled down as a whole, so its lines break as on paper. */
  .sheet {
    flex: none;
    width: calc(var(--sheet-width) * var(--sheet-scale));
    height: calc(var(--sheet-height) * var(--sheet-scale));
    box-shadow: 0 2px 12px rgb(0 0 0 / 30%);
    print-color-adjust: exact;
    -webkit-print-color-adjust: exact;
  }

  .sheet-page {
    width: var(--sheet-width);
    height: var(--sheet-height);
    transform: scale(var(--sheet-scale));
    transform-origin: top left;
  }

  @media print {
    .certificates,
    .sheets {
      display: block;
    }

    .sheet {
      width: var(--sheet-width);
      height: var(--sheet-height);
      box-shadow: none;
      break-after: page;
      break-inside: avoid;
    }

    .sheet-page {
      transform: none;
    }

    .sheet:last-child {
      break-after: auto;
    }
  }
</style>
