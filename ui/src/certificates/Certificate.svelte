<script lang="ts">
  // One certificate, an A4 page, in the design chosen.

  import type { CertificateDesign } from '../lib/api';
  import Classic from './Classic.svelte';
  import Kids from './Kids.svelte';
  import Minimal from './Minimal.svelte';
  import Motorsport from './Motorsport.svelte';
  import Retro from './Retro.svelte';
  import type { DesignProps } from './props';

  interface Props extends DesignProps {
    design: CertificateDesign;
  }

  let { design, certificate, texts, subtitle, photo, carImage, logo, language, t }: Props =
    $props();

  const designs = {
    classic: Classic,
    motorsport: Motorsport,
    minimal: Minimal,
    retro: Retro,
    kids: Kids,
  } satisfies Record<CertificateDesign, unknown>;
  const Design = $derived(designs[design] ?? Classic);
</script>

<Design {certificate} {texts} {subtitle} {photo} {carImage} {logo} {language} {t} />
