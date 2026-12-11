<script lang="ts">
  // One certificate, an A4 page, in the design chosen.

  import type { CertificateDesign, CertificateTexts } from '../lib/api';
  import type { Certificate } from '../lib/certificates';
  import type { Language, MessageKey, Params } from '../lib/i18n';
  import Classic from './Classic.svelte';

  interface Props {
    design: CertificateDesign;
    certificate: Certificate;
    texts: CertificateTexts;
    subtitle: string;
    /** Where the driver's photo is served, if the design shows one. */
    photo: string | null;
    language: Language;
    t: (key: MessageKey, params?: Params) => string;
  }

  let { design, certificate, texts, subtitle, photo, language, t }: Props = $props();

  const designs: Partial<Record<CertificateDesign, typeof Classic>> = { classic: Classic };
  const Design = $derived(designs[design] ?? Classic);
</script>

<Design {certificate} {texts} {subtitle} {photo} {language} {t} />
