<script lang="ts">
  // One certificate, an A4 page, in the design chosen: one built in by its
  // name, or a design of one's own by its id, drawn from `own`. Without the
  // design of one's own it names, the classic one.

  import type { CertificateDesignDetail } from '../lib/api';
  import { isBuiltinDesign, type BuiltinCertificateDesign } from '../lib/certificates';
  import Classic from './Classic.svelte';
  import Kids from './Kids.svelte';
  import Minimal from './Minimal.svelte';
  import Motorsport from './Motorsport.svelte';
  import OwnDesign from './OwnDesign.svelte';
  import Retro from './Retro.svelte';
  import type { DesignProps } from './props';

  interface Props extends DesignProps {
    /** A design built in by its name, or one of one's own by its id. */
    design: string;
    /** The design of one's own that `design` names, if it is one. */
    own?: CertificateDesignDetail | null;
  }

  let {
    design,
    own = null,
    certificate,
    texts,
    subtitle,
    photo,
    carImage,
    logo,
    language,
    t,
  }: Props = $props();

  const designs = {
    classic: Classic,
    motorsport: Motorsport,
    minimal: Minimal,
    retro: Retro,
    kids: Kids,
  } satisfies Record<BuiltinCertificateDesign, unknown>;
  const ownDesign = $derived(own !== null && own.id === design ? own : null);
  const Design = $derived(isBuiltinDesign(design) ? designs[design] : Classic);
</script>

{#if ownDesign}
  <OwnDesign
    design={ownDesign}
    {certificate}
    {texts}
    {subtitle}
    {photo}
    {carImage}
    {logo}
    {language}
    {t}
  />
{:else}
  <Design {certificate} {texts} {subtitle} {photo} {carImage} {logo} {language} {t} />
{/if}
