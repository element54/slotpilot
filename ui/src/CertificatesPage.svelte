<script lang="ts">
  // The certificates of a saved result: the print view with the texts
  // filled in from the result and kept with it, places 1–3 ticked at
  // first.

  import type { Api, CertificateTexts, Role, SavedResult } from './lib/api';
  import {
    certificatesOf,
    imagesOf,
    preselected,
    subtitleOf,
    textsOf,
    trackLogoUrl,
  } from './lib/certificates';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { can } from './lib/permissions';
  import { resultTitle } from './lib/results';
  import CertificatePrint from './CertificatePrint.svelte';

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
</script>

<CertificatePrint
  {api}
  {t}
  {language}
  {role}
  title={resultTitle(saved.result, t)}
  {certificates}
  podium={() => preselected(saved.result)}
  key={saved.id}
  bind:texts
  {subtitle}
  images={imagesOf(certificates, saved.result)}
  logo={trackLogoUrl(saved.result.track.id)}
  onkeep={keep}
  onreset={reset}
  resetDisabled={mayEdit && !keptTexts}
  hint={mayEdit ? (keptTexts ? t('certificates.saved') : '') : t('certificates.not_saved')}
  {onback}
  {onfailed}
/>
