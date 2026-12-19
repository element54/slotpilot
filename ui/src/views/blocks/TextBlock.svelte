<script lang="ts">
  // The block `text`: the club's own words in the display's language
  // (lib/blocks/text.ts), in one of four sizes in design pixels, so that it
  // has a height of its own in a row of `fit_rows`, standing in the middle
  // of its field, on the page or in a box in the surface colour as the TV's
  // foot is.
  import type { FormValues } from '../../lib/form/described';
  import type { Language } from '../../lib/i18n';
  import { TEXT_PIXELS, textShown } from '../../lib/blocks/text';

  let {
    options,
    language,
  }: {
    options: Readonly<FormValues>;
    /** The display's language. */
    language: Language;
  } = $props();

  const shown = $derived(textShown(options, language));
</script>

<div
  class="text-block"
  class:box={shown.box}
  class:title={shown.size === 'title' || shown.size === 'large'}
  style:--text-size={TEXT_PIXELS[shown.size]}
  style:text-align={shown.align}
>
  {#if shown.text !== ''}<p>{shown.text}</p>{/if}
</div>

<style>
  .text-block {
    flex: 1;
    min-width: 0;
    min-height: 0;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    justify-content: center;
    overflow: hidden;
    color: var(--fg);
    font-size: calc(var(--text-size) * var(--v));
    line-height: 1.2;
  }

  .title {
    font-weight: 700;
  }

  .box {
    padding: calc(14 * var(--v)) calc(24 * var(--v));
    border-radius: calc(12 * var(--v));
    background: var(--surface);
  }

  p {
    margin: 0;
    white-space: pre-line;
    overflow-wrap: anywhere;
  }
</style>
