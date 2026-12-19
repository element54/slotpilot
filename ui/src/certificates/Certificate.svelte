<script lang="ts">
  // One certificate, an A4 page, in the design chosen: one built in by its
  // name, or a design of one's own by its id, drawn from `own`. Without the
  // design of one's own it names, the classic one. The designs built in
  // are field designs (lib/certificateDesign/builtin/), drawn like a
  // design of one's own.

  import type { CertificateDesignDetail } from '../lib/api';
  import { builtinFieldDesign, isBuiltinFieldDesign } from '../lib/certificateDesign/builtin';
  import OwnDesign from './OwnDesign.svelte';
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

  /** The field design to draw: one's own, or one built in (classic for a
   * design that is neither). */
  const fieldDesign = $derived.by(() => {
    if (own !== null && own.id === design) return own;
    if (isBuiltinFieldDesign(design)) return builtinFieldDesign(design);
    return builtinFieldDesign('classic');
  });
</script>

<OwnDesign
  design={fieldDesign}
  {certificate}
  {texts}
  {subtitle}
  {photo}
  {carImage}
  {logo}
  {language}
  {t}
/>
