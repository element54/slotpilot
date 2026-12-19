<script lang="ts">
  // The head of a printout: its logo at the top right, at most 20 mm high,
  // the first of `logos` that loads (lib/printLogo.ts says which, ending
  // with SlotPilot's). Only on paper, unless `screen`: the sign-up poster's
  // sheet is its print preview. Nothing at all when none loads, so no gap
  // is left.
  import type { MessageKey, Params } from './lib/i18n';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    /** Where the logos are served, in turn (`printoutLogos`). */
    logos: readonly string[];
    /** Shown on the screen too, not only on paper. */
    screen?: boolean;
  }

  let { t, logos, screen = false }: Props = $props();

  /** The addresses that did not load. */
  let failed = $state<ReadonlySet<string>>(new Set());
  const logo = $derived(logos.find((address) => !failed.has(address)) ?? null);
</script>

{#if logo}
  <div class="print-header" class:print-only={!screen}>
    <img src={logo} alt={t('print.logo')} onerror={() => (failed = new Set(failed).add(logo))} />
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
