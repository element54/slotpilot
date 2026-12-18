<script lang="ts">
  // The logo of the page's area: that of its theme, else SlotPilot's, each
  // in the version that suits the colour scheme (light lettering on dark
  // pages, dark lettering on light ones). A theme with one logo shows it in
  // both. `slotpilot` always shows SlotPilot's (the about page, the setup).
  import { appearance, pageArea } from './lib/appearance/state.svelte';

  interface Props {
    /** The logo's height, as a CSS length. */
    height?: string;
    /** SlotPilot's logo whatever the theme. */
    slotpilot?: boolean;
  }

  let { height = '56px', slotpilot = false }: Props = $props();

  const area = pageArea();
  const light = $derived(slotpilot ? null : appearance.logo(area, 'light'));
  const dark = $derived(slotpilot ? null : appearance.logo(area, 'dark'));
  const name = $derived((slotpilot ? null : appearance.name(area)) ?? 'SlotPilot');
</script>

<span class="logo" style:--logo-height={height}>
  <img class="on-dark" src={dark ?? '/logo-dark.svg'} alt={dark ? name : 'SlotPilot'} />
  <img class="on-light" src={light ?? '/logo-light.svg'} alt={light ? name : 'SlotPilot'} />
</span>

<style>
  .logo {
    display: inline-flex;
  }

  img {
    display: block;
    height: var(--logo-height);
  }

  .on-dark,
  :global(:root[data-theme='dark']) .on-light {
    display: none;
  }

  :global(:root[data-theme='dark']) .on-dark {
    display: block;
  }
</style>
