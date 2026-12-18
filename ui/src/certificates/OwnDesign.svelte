<script lang="ts">
  // A certificate in a design of one's own: an A4 page in mm, portrait or
  // landscape, with the paper's colour, a background image that covers
  // it, and the design's fields placed on it in their order. A text gets
  // smaller down to its smallest size, then wraps; what still does not
  // fit runs out of its field at the bottom and is never cut off. A field
  // whose text or image the certificate lacks draws nothing. See
  // docs/development/extensions.md, "Certificate designs".

  import type { CertificateDesignDetail, CertificateField } from '../lib/api';
  import { useFontCss } from '../lib/certificateDesign/fontStyles';
  import {
    backgroundImage,
    designFontCss,
    fieldImage,
    fieldText,
    fieldValues,
    fitOptions,
    frameStyle,
    isTextField,
    labelScale,
    safeColor,
    textStyle,
    type DesignData,
  } from '../lib/certificateDesign/render';
  import { pageSize } from '../lib/certificateDesign/validate';
  import { fit } from '../lib/fit';
  import type { DesignProps } from './props';

  interface Props extends DesignProps {
    /** The design, its files by path with their addresses (a draft's may
     * be `blob:` addresses of this page). */
    design: CertificateDesignDetail;
    /** The page's origin, the only one a `blob:` address may have. */
    origin?: string;
    /** Told for each text field, after each measuring, whether its text
     * runs out of the field. */
    onoverflow?: (field: number, over: boolean) => void;
  }

  let {
    design,
    certificate,
    texts,
    subtitle,
    photo,
    carImage,
    logo,
    language,
    t,
    origin = location.origin,
    onoverflow,
  }: Props = $props();

  const data: DesignData = $derived({
    certificate,
    texts,
    subtitle,
    photo,
    carImage,
    logo,
    language,
    t,
  });
  const size = $derived(pageSize(design.design.page));
  const background = $derived(backgroundImage(design, origin));
  const fontCss = $derived(designFontCss(design, origin));
  /** Images that did not load, left out. */
  let failed = $state<string[]>([]);

  $effect(() => {
    if (fontCss !== '') return useFontCss(fontCss);
  });

  /** Tells whether the text of the field at `index` runs out of it. */
  const report = (index: number) =>
    onoverflow === undefined
      ? undefined
      : (node: HTMLElement) => {
          const field = node.closest<HTMLElement>('.field');
          if (field === null) return;
          const over =
            field.scrollHeight > field.clientHeight + 1 ||
            field.scrollWidth > field.clientWidth + 1;
          onoverflow(index, over);
        };

  const imageOf = (field: CertificateField) => {
    const src = fieldImage(field, data, design, origin);
    return src === null || failed.includes(src) ? null : src;
  };
</script>

<div
  class="page"
  style="width: {size.width}mm; height: {size.height}mm; background-color: {safeColor(
    design.design.paper,
    '#ffffff',
  )};"
>
  {#if background && !failed.includes(background)}
    <img
      class="background"
      src={background}
      alt=""
      onerror={() => (failed = [...failed, background])}
    />
  {/if}
  {#each design.design.fields as field, index (index)}
    {#if isTextField(field)}
      {@const text = fieldText(field, data)}
      <div class="field text {field.kind}" style="{frameStyle(field)} {textStyle(field, design)}">
        {#if field.kind === 'values'}
          {@const values = fieldValues(data)}
          {@const label = `font-size: ${labelScale(field)}em; color: ${safeColor(field.label_color, safeColor(field.color))};`}
          {#if values.length > 0}
            <div
              class="values {field.layout === 'column' ? 'column' : 'row'}"
              style:--count={values.length}
            >
              {#each values as value (value.id)}
                {#if field.layout === 'column'}
                  <div
                    class="fit"
                    use:fit={{ ...fitOptions(field), key: value.value, onfit: report(index) }}
                  >
                    <span style={label}>{value.label}:</span>
                    {value.value}
                  </div>
                {:else}
                  <div
                    class="fit"
                    use:fit={{ ...fitOptions(field), key: value.value, onfit: report(index) }}
                  >
                    <div>{value.value}</div>
                    <div class="label" style={label}>{value.label}</div>
                  </div>
                {/if}
              {/each}
            </div>
          {/if}
        {:else}
          {#if field.kind === 'signature'}
            <div
              class="line"
              style="border-top-color: {safeColor(field.line_color, safeColor(field.color))};"
            ></div>
          {/if}
          {#if text !== ''}
            <div
              class="fit"
              use:fit={{
                ...fitOptions(field),
                breaks: field.kind === 'text',
                key: text,
                onfit: report(index),
              }}
            >
              {text}
            </div>
          {/if}
        {/if}
      </div>
    {:else}
      {@const src = imageOf(field)}
      {#if src !== null}
        <div class="field image" style={frameStyle(field)}>
          <img
            {src}
            alt=""
            class:cover={'fit' in field && field.fit === 'cover'}
            onerror={() => (failed = [...failed, src])}
          />
        </div>
      {/if}
    {/if}
  {/each}
</div>

<style>
  .page {
    position: relative;
    overflow: hidden;
    color: #000;
    print-color-adjust: exact;
    -webkit-print-color-adjust: exact;
  }

  .background {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .field {
    position: absolute;
    box-sizing: border-box;
  }

  /* Down the middle; what does not fit runs out at the bottom (auto
     margins give way to the start, unlike centring). */
  .text {
    display: flex;
    flex-direction: column;
    line-height: 1.15;
    overflow: visible;
  }

  .text > .fit,
  .values {
    width: 100%;
    margin-block: auto;
  }

  .fit {
    overflow-wrap: anywhere;
  }

  .signature {
    justify-content: flex-start;
  }

  .signature > .line {
    flex: none;
    border-top: 0.3mm solid;
  }

  .signature > .fit {
    margin-block: 0;
    padding-top: 1.5mm;
  }

  .values {
    font-variant-numeric: lining-nums tabular-nums;
  }

  .values.row {
    display: grid;
    grid-template-columns: repeat(var(--count), minmax(0, 1fr));
  }

  .values.row .label {
    margin-top: 0.5mm;
  }

  .image img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  .image img.cover {
    object-fit: cover;
  }
</style>
