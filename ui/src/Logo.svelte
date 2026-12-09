<script lang="ts">
  // The SlotPilot logo, in the version that suits the page's theme: light
  // lettering on dark pages, dark lettering on light ones.

  interface Props {
    /** The logo's height, as a CSS length. */
    height?: string;
  }

  let { height = '56px' }: Props = $props();
</script>

<span class="logo" style:--logo-height={height}>
  <img class="on-dark" src="/logo-dark.svg" alt="SlotPilot" />
  <img class="on-light" src="/logo-light.svg" alt="SlotPilot" />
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
