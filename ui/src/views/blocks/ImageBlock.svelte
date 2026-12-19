<script lang="ts">
  // The block `image`: an image of the layout's package as large as its
  // field allows, whole or filling it (lib/blocks/image.ts). It lies over
  // its field rather than sizing it, so in a row of `fit_rows` it takes the
  // height the other blocks give the row. Without an image, or when it
  // cannot be loaded, the field stays empty.
  import type { FormValues } from '../../lib/form/described';
  import { imageFit } from '../../lib/blocks/image';

  let {
    image,
    options,
  }: {
    /** Where the image is served; `null`: none. */
    image: string | null;
    options: Readonly<FormValues>;
  } = $props();

  let failed = $state<string | null>(null);
</script>

<div class="image-block">
  {#if image !== null && image !== failed}
    <img src={image} alt="" style:object-fit={imageFit(options)} onerror={() => (failed = image)} />
  {/if}
</div>

<style>
  .image-block {
    flex: 1;
    position: relative;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }

  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }
</style>
