<script lang="ts">
  // The logo of the page's area: that of its theme, else SlotPilot's, each
  // in the version that suits the colour scheme (light lettering on dark
  // pages, dark lettering on light ones). A theme with one logo shows it in
  // both. `slotpilot` always shows SlotPilot's (the about page, the setup).
  // A theme's logo that does not load gives way to SlotPilot's.
  // Its text is the theme's name, a built-in theme's in the page's language.
  import { appearance, pageArea } from './lib/appearance/state.svelte';
  import { languageOf, themeName } from './lib/extensions';
  import { translate, type MessageKey } from './lib/i18n';

  interface Props {
    /** The logo's height, as a CSS length. */
    height?: string;
    /** SlotPilot's logo whatever the theme. */
    slotpilot?: boolean;
  }

  let { height = '56px', slotpilot = false }: Props = $props();

  const area = pageArea();
  /** The theme's logos that did not load. */
  let failed = $state<ReadonlySet<string>>(new Set());
  const fail = (address: string | null) => {
    if (address !== null) failed = new Set(failed).add(address);
  };
  const loading = (address: string | null) =>
    address === null || failed.has(address) ? null : address;
  const light = $derived(slotpilot ? null : loading(appearance.logo(area, 'light')));
  const dark = $derived(slotpilot ? null : loading(appearance.logo(area, 'dark')));
  const theme = $derived(slotpilot ? null : appearance.themes[area]);
  const name = $derived(
    theme === null
      ? 'SlotPilot'
      : themeName(theme, (key: MessageKey) =>
          translate(languageOf(document.documentElement.lang), key),
        ),
  );
</script>

<span class="logo" style:--logo-height={height}>
  <img
    class="on-dark"
    src={dark ?? '/logo-dark.svg'}
    alt={dark ? name : 'SlotPilot'}
    onerror={() => fail(dark)}
  />
  <img
    class="on-light"
    src={light ?? '/logo-light.svg'}
    alt={light ? name : 'SlotPilot'}
    onerror={() => fail(light)}
  />
</span>

<style>
  .logo {
    display: inline-flex;
    max-width: 100%;
  }

  img {
    display: block;
    height: var(--logo-height);
    /* Smaller where there is less room than its height asks for. */
    min-width: 0;
    max-width: 100%;
    object-fit: contain;
  }

  .on-dark,
  :global(:root[data-theme='dark']) .on-light {
    display: none;
  }

  :global(:root[data-theme='dark']) .on-dark {
    display: block;
  }
</style>
