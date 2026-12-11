<script lang="ts">
  // One certificate, an A4 page, in the design chosen.

  import type { CertificateDesign, CertificateTexts } from '../lib/api';
  import type { Certificate } from '../lib/certificates';
  import type { Language, MessageKey, Params } from '../lib/i18n';
  import Classic from './Classic.svelte';
  import Kids from './Kids.svelte';
  import Minimal from './Minimal.svelte';
  import Motorsport from './Motorsport.svelte';
  import Retro from './Retro.svelte';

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

  const designs = {
    classic: Classic,
    motorsport: Motorsport,
    minimal: Minimal,
    retro: Retro,
    kids: Kids,
  } satisfies Record<CertificateDesign, unknown>;
  const Design = $derived(designs[design] ?? Classic);
</script>

<Design {certificate} {texts} {subtitle} {photo} {language} {t} />
