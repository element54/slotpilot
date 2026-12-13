<script lang="ts">
  // The logo of the track in the header of a race view, beside SlotPilot's:
  // small, as wide as it is but not endlessly. Nothing at all without a
  // logo, or when it cannot be loaded.

  interface Props {
    /** Where the logo is served, with its version; `null`: none. */
    src: string | null;
    /** The track's name. */
    name: string;
    /** The logo's height, as a CSS length. */
    height: string;
  }

  let { src, name, height }: Props = $props();

  let failed = $state<string | null>(null);
</script>

{#if src && src !== failed}
  <img {src} alt={name} style:height onerror={() => (failed = src)} />
{/if}

<style>
  img {
    display: block;
    flex: none;
    max-width: 22vw;
    object-fit: contain;
  }
</style>
