<script lang="ts">
  // The certificates of a saved result: a print view with one A4 page per
  // driver or team, the design chosen from small previews, the texts
  // filled in from the result and kept with it, and the entrants to print
  // ticked (places 1–3 at first). Printing and PDF go through the browser;
  // only the pages are printed.

  import type { Api, CertificateDesign, CertificateTexts, Role, SavedResult } from './lib/api';
  import {
    carImageUrl,
    certificatesOf,
    designs,
    driverPhotoUrl,
    imagesOf,
    preselected,
    subtitleOf,
    textsOf,
    trackLogoUrl,
    type Certificate,
  } from './lib/certificates';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { can } from './lib/permissions';
  import { resultTitle } from './lib/results';
  import CertificateSheet from './certificates/Certificate.svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Printer from '@lucide/svelte/icons/printer';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    role: Role | null;
    saved: SavedResult;
    /** Called with the result after its texts were kept or forgotten. */
    onsaved: (saved: SavedResult) => void;
    onback: () => void;
    /** Called with an error to show, e.g. a failed save. */
    onfailed: (problem: unknown) => void;
  }

  let { api, t, language, role, saved, onsaved, onback, onfailed }: Props = $props();

  const mayEdit = $derived(can(role, 'edit_certificates'));
  const certificates = $derived(certificatesOf(saved.result, language, t));

  let design = $state<CertificateDesign>('classic');
  // The design printed last, as the service remembers it.
  $effect(() => {
    api
      .certificateSettings()
      .then((settings) => (design = settings.design))
      .catch(() => {
        // Keep the classic design.
      });
  });

  function choose(next: CertificateDesign) {
    design = next;
    if (mayEdit) api.setCertificateSettings({ design: next }).catch(onfailed);
  }

  // The texts as the form shows them: from the result, again when another
  // result or language comes, and after a save.
  let texts = $state<CertificateTexts>({ event: '', location: '', date: '', signature: '' });
  let keptTexts = $state(false);
  $effect(() => {
    texts = { ...textsOf(saved, language, t) };
    keptTexts = saved.certificate !== null;
  });
  const subtitle = $derived(subtitleOf(saved.result, texts.event, t));

  async function keep() {
    if (!mayEdit) return;
    try {
      onsaved(await api.setCertificate(saved.id, texts));
    } catch (problem) {
      onfailed(problem);
    }
  }

  async function reset() {
    if (mayEdit) {
      try {
        onsaved(await api.forgetCertificate(saved.id));
      } catch (problem) {
        onfailed(problem);
      }
    } else {
      texts = { ...textsOf({ ...saved, certificate: null }, language, t) };
    }
  }

  let chosen = $state(new Set<number>());
  let chosenFor = -1;
  $effect(() => {
    if (chosenFor === saved.id) return;
    chosenFor = saved.id;
    chosen = preselected(saved.result);
  });
  const printed = $derived(certificates.filter((certificate) => chosen.has(certificate.index)));
  const sample = $derived(printed[0] ?? certificates[0]);

  function toggle(index: number, on: boolean) {
    const next = new Set(chosen);
    if (on) next.add(index);
    else next.delete(index);
    chosen = next;
  }

  // The images that exist now, by their address; one that is gone, or
  // whose driver, car or track is, gets none and the design leaves it out.
  // Loaded anew each time, past the browser's cache, which would keep an
  // image replaced since.
  const opened = Date.now();
  let images = $state(new Map<string, string>());
  $effect(() => {
    let current = true;
    images = new Map();
    for (const address of imagesOf(certificates, saved.result)) {
      const image = new Image();
      const url = `${address}?v=${opened}`;
      image.onload = () => {
        if (current) images = new Map(images).set(address, url);
      };
      image.src = url;
    }
    return () => (current = false);
  });
  const shown = (address: string | null) =>
    address === null ? null : (images.get(address) ?? null);
  const imageProps = ({ photoDriver, photoCar }: Certificate) => ({
    photo: shown(photoDriver === null ? null : driverPhotoUrl(photoDriver)),
    carImage: shown(photoCar === null ? null : carImageUrl(photoCar)),
    logo: shown(trackLogoUrl(saved.result.track.id)),
  });
</script>

<svelte:head>
  <link rel="stylesheet" href="/fonts/certificates.css" />
  <!-- Only while the certificates are shown: each one an A4 page of its
       own, without margins, and nothing else printed. -->
  {@html `<style>
    @page { size: A4 portrait; margin: 0; }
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
    <h2>{t('certificates.title')} · {resultTitle(saved.result, t)}</h2>

    <fieldset class="plain">
      <legend>{t('certificates.design')}</legend>
      <div class="designs">
        {#each designs as option (option)}
          <label class="design" class:chosen={design === option}>
            <input
              class="visually-hidden"
              type="radio"
              name="certificate-design"
              value={option}
              checked={design === option}
              onchange={() => choose(option)}
            />
            <span class="preview" aria-hidden="true">
              {#if sample}
                <span class="scaled">
                  <CertificateSheet
                    design={option}
                    certificate={sample}
                    {texts}
                    {subtitle}
                    {...imageProps(sample)}
                    {language}
                    {t}
                  />
                </span>
              {/if}
            </span>
            <span class="name">{t(`certificates.design.${option}`)}</span>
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
            <input bind:value={texts.event} maxlength="200" onchange={keep} />
          </label>
          <label>
            {t('certificates.location')}
            <input bind:value={texts.location} maxlength="200" onchange={keep} />
          </label>
        </div>
        <div class="pair">
          <label>
            {t('certificates.date')}
            <input bind:value={texts.date} maxlength="200" onchange={keep} />
          </label>
          <label>
            {t('certificates.signature')}
            <input bind:value={texts.signature} maxlength="200" onchange={keep} />
          </label>
        </div>
        <div class="buttons">
          <button onclick={reset} disabled={mayEdit && !keptTexts}>
            <RotateCcw />{t('certificates.reset')}
          </button>
        </div>
        <p class="hint">
          {mayEdit ? (keptTexts ? t('certificates.saved') : '') : t('certificates.not_saved')}
        </p>
      </fieldset>

      <fieldset>
        <legend>{t('certificates.entrants')}</legend>
        <div class="buttons">
          <button onclick={() => (chosen = new Set(certificates.map((c) => c.index)))}>
            {t('certificates.all')}
          </button>
          <button onclick={() => (chosen = preselected(saved.result))}>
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
      <p class="hint">{t('certificates.empty')}</p>
    {/if}
  </div>

  <div class="sheets">
    {#each printed as certificate (certificate.index)}
      <div class="sheet">
        <CertificateSheet
          {design}
          {certificate}
          {texts}
          {subtitle}
          {...imageProps(certificate)}
          {language}
          {t}
        />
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

  /* A4 at a sixth of its size: 35 × 49.5 mm. */
  .preview {
    display: block;
    width: 35mm;
    height: 49.5mm;
    overflow: hidden;
    box-shadow: 0 1px 4px rgb(0 0 0 / 25%);
    background: #fff;
  }

  .scaled {
    display: block;
    width: 210mm;
    height: 297mm;
    transform: scale(calc(1 / 6));
    transform-origin: top left;
    pointer-events: none;
  }

  .columns {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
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

  .sheet {
    width: 210mm;
    height: 297mm;
    flex: none;
    box-shadow: 0 2px 12px rgb(0 0 0 / 30%);
    print-color-adjust: exact;
    -webkit-print-color-adjust: exact;
  }

  @media print {
    .certificates,
    .sheets {
      display: block;
    }

    .sheet {
      box-shadow: none;
      break-after: page;
      break-inside: avoid;
    }

    .sheet:last-child {
      break-after: auto;
    }
  }
</style>
