<script lang="ts">
  // The block `logo`: the one logo of a race view (RaceLogo.svelte: the
  // track's, else the theme's of the display, else SlotPilot's), or the
  // image the layout gives it in front of that, as high as the field
  // allows; its settings say which may show (lib/blocks/logo.ts).
  import RaceLogo from '../RaceLogo.svelte';
  import type { FormValues } from '../../lib/form/described';
  import { logosShown } from '../../lib/blocks/logo';
  import type { ViewProps } from '../../lib/views/props';

  let {
    snapshot,
    trackLogo = null,
    showLogo = true,
    image = null,
    options,
  }: Pick<ViewProps, 'snapshot' | 'trackLogo' | 'showLogo'> & {
    /** Where the layout's image in front of the display's logo is served;
     * `null`: none. */
    image?: string | null;
    options: Readonly<FormValues>;
  } = $props();

  const shown = $derived(logosShown(options, trackLogo, showLogo, image));
</script>

<div class="logo-block">
  <!-- As high as the field allows for a logo about four times as wide as high. -->
  <RaceLogo
    track={shown.track}
    name={snapshot.track.name}
    height="min(80cqh, 21cqw)"
    image={shown.image}
    theme={shown.theme}
  />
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
    overflow: hidden;
  }
</style>
