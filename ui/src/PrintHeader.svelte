<script lang="ts">
  // The head of a printout: its logo at the top right, at most 20 mm high
  // (lib/printLogo.ts says which). Only on paper, unless `screen`: the
  // sign-up poster's sheet is its print preview. Nothing at all without a
  // logo, or when it cannot be loaded, so no gap is left.
  import type { MessageKey, Params } from './lib/i18n';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    /** Where the logo is served; `null`: none. */
    logo: string | null;
    /** Shown on the screen too, not only on paper. */
    screen?: boolean;
  }

  let { t, logo, screen = false }: Props = $props();

  let failed = $state<string | null>(null);
</script>

{#if logo && logo !== failed}
  <div class="print-header" class:print-only={!screen}>
    <img src={logo} alt={t('print.logo')} onerror={() => (failed = logo)} />
  </div>
{/if}

<style>
  .print-header {
    display: flex;
    justify-content: flex-end;
    margin-bottom: 4mm;
  }

  img {
    display: block;
    height: 20mm;
    max-width: 70mm;
    object-fit: contain;
    object-position: right center;
  }
</style>
