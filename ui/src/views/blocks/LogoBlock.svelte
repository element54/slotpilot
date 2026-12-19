<script lang="ts">
  // The block `logo`: the logo of the display's theme (Logo.svelte, as in
  // the head of the race views), or the image the layout gives it in its
  // place, and the track's logo beside it, as high as the field allows
  // (lib/blocks/logo.ts).
  import Logo from '../../Logo.svelte';
  import TrackLogo from '../../TrackLogo.svelte';
  import type { FormValues } from '../../lib/form/described';
  import { logosShown } from '../../lib/blocks/logo';
  import type { ViewProps } from '../../lib/views/props';

  let {
    snapshot,
    trackLogo = null,
    image = null,
    options,
  }: Pick<ViewProps, 'snapshot' | 'trackLogo'> & {
    /** Where the layout's image in place of the display's logo is served;
     * `null`: none. */
    image?: string | null;
    options: Readonly<FormValues>;
  } = $props();

  const shown = $derived(logosShown(options, trackLogo, image));
  /** As high as the field allows for a logo about four times as wide as
   * high; two logos share the width. */
  const height = $derived(
    shown.display && shown.track !== null ? 'min(80cqh, 12cqw)' : 'min(80cqh, 21cqw)',
  );
</script>

<div class="logo-block">
  {#if shown.image !== null}
    <img class="own" src={shown.image} alt="" style:height />
  {:else if shown.display}
    <Logo {height} />
  {/if}
  <TrackLogo src={shown.track} name={snapshot.track.name} {height} />
</div>

<style>
  .logo-block {
    flex: 1;
    min-width: 0;
    min-height: 0;
    container-type: size;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: calc(24 * var(--v));
    overflow: hidden;
  }

  .own {
    display: block;
    max-width: 100%;
    object-fit: contain;
  }
</style>
