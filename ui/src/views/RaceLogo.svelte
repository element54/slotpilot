<script lang="ts">
  // The one logo of a race view (lib/views/logo.ts): the track's logo,
  // else the logo of the display's theme, else SlotPilot's (both by
  // Logo.svelte, in the version for the colour scheme). One that does not
  // load gives way to the next. The block `logo` may put the layout's own
  // image in front and leave out the theme's logo (lib/blocks/logo.ts).
  // The track's logo is as wide as it is, but not endlessly.
  import Logo from '../Logo.svelte';

  interface Props {
    /** Where the track's logo is served, with its version; `null`: none,
     * or the display hides it. */
    track: string | null;
    /** The track's name. */
    name: string;
    /** The logo's height, as a CSS length. */
    height: string;
    /** Where the layout's own image in front is served; `null`: none. */
    image?: string | null;
    /** Whether the theme's logo, else SlotPilot's, comes last. */
    theme?: boolean;
  }

  let { track, name, height, image = null, theme = true }: Props = $props();

  /** The addresses that did not load. */
  let failed = $state<ReadonlySet<string>>(new Set());
  const fail = (address: string) => (failed = new Set(failed).add(address));
</script>

{#if image && !failed.has(image)}
  <img class="own" src={image} alt="" style:height onerror={() => fail(image)} />
{:else if track && !failed.has(track)}
  <!-- Inline as Logo.svelte is, so the line around it keeps its height. -->
  <span class="track">
    <img src={track} alt={name} style:height onerror={() => fail(track)} />
  </span>
{:else if theme}
  <Logo {height} />
{/if}

<style>
  img {
    display: block;
    flex: none;
    object-fit: contain;
  }

  .track {
    display: inline-flex;
    flex: none;
  }

  .track img {
    max-width: 22vw;
  }

  .own {
    max-width: 100%;
  }
</style>
