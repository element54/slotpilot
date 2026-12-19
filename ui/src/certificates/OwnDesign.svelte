<script lang="ts">
  // A certificate in a field design (one of one's own or one built in):
  // an A4 page in mm, portrait or landscape, with the paper's colour, a
  // background image that covers it, and the design's fields placed on it
  // in their order, each at its `y` or below the field it follows. A text
  // gets smaller down to its smallest size, then wraps; what still does
  // not fit runs out of its field and is never cut off. A field whose text
  // or image the certificate lacks draws nothing and takes no room from
  // the fields following it. See docs/development/extensions.md,
  // "Certificate designs".

  import type { CertificateDesignDetail, CertificateField } from '../lib/api';
  import { useFontCss } from '../lib/certificateDesign/fontStyles';
  import {
    backgroundImage,
    designFontCss,
    fieldImage,
    fieldText,
    fieldTops,
    fieldValues,
    fitOptions,
    frameStyle,
    imageStyle,
    labelStyle,
    placeParts,
    placeScale,
    placeStyles,
    rowLabelStyle,
    safeColor,
    savedRoom,
    spacingStyle,
    textStyle,
    valignStyle,
    valuesBlockStyle,
    type DesignData,
  } from '../lib/certificateDesign/render';
  import { isImageKind, isTextKind, pageSize } from '../lib/certificateDesign/validate';
  import { fit } from '../lib/fit';
  import type { DesignProps } from './props';

  /** Pixels in a mm, as CSS has them. */
  const mmToPx = 96 / 25.4;

  interface Props extends DesignProps {
    /** The design, its files by path with their addresses (a draft's may
     * be `blob:` addresses of this page). */
    design: CertificateDesignDetail;
    /** The page's origin, the only one a `blob:` address may have. */
    origin?: string;
    /** Told for each text field, after each measuring, whether its text
     * runs out of the field. */
    onoverflow?: (field: number, over: boolean) => void;
    /** Told where each field starts down the page, in mm, whenever that
     * changes (fields following others move with what they follow). */
    onlayout?: (tops: number[]) => void;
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
    onlayout,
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

  /** The room in mm each field aligned to the top leaves free below its
   * text (fewer lines or values, a smaller size to fit), which the
   * fields following it take up. */
  let saved = $state<number[]>([]);

  /** A Svelte action on the block of text of the field at `index`
   * aligned to the top: keeps the room it leaves free in `saved`. */
  function room(node: HTMLElement, index: number) {
    let at = index;
    const measure = () => {
      const field = node.closest<HTMLElement>('.field');
      if (field === null || at < 0) return;
      const free = savedRoom(
        field.getBoundingClientRect().height,
        node.getBoundingClientRect().height,
      );
      const mm = Math.round((free / mmToPx) * 1000) / 1000;
      if ((saved[at] ?? 0) !== mm) {
        const next = [...saved];
        next[at] = mm;
        saved = next;
      }
    };
    measure();
    const observer =
      typeof ResizeObserver === 'undefined' ? undefined : new ResizeObserver(measure);
    observer?.observe(node);
    return {
      update(next: number) {
        at = next;
        measure();
      },
      destroy() {
        observer?.disconnect();
        if (at >= 0 && (saved[at] ?? 0) !== 0) {
          const next = [...saved];
          next[at] = 0;
          saved = next;
        }
      },
    };
  }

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

  /** Whether a field gives the room below its text to those following. */
  const top = (field: CertificateField) => 'valign' in field && field.valign === 'top';

  const imageOf = (field: CertificateField) => {
    const src = fieldImage(field, data, design, origin);
    return src === null || failed.includes(src) ? null : src;
  };
  const values = $derived(fieldValues(data));
  const shownTexts = $derived(design.design.fields.map((field) => fieldText(field, data)));
  /** Whether each field shows something, so it takes room. */
  const shows = $derived(
    design.design.fields.map((field, index) => {
      if (isImageKind(field.kind)) return imageOf(field) !== null;
      if (field.kind === 'values') return values.length > 0;
      if (!isTextKind(field.kind) || field.kind === 'place' || field.kind === 'signature') {
        return true;
      }
      return shownTexts[index] !== '';
    }),
  );
  const tops = $derived(
    fieldTops(
      design.design.fields,
      (index) => shows[index],
      (index) => saved[index] ?? 0,
    ),
  );
  const place = $derived(placeParts(data));

  $effect(() => {
    onlayout?.(tops);
  });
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
    {@const frame = frameStyle(field, tops[index])}
    {#if field.kind === 'line'}
      <div
        class="field line"
        style="{frame} border-top: {field.thickness}mm solid {safeColor(field.color)};"
      ></div>
    {:else if field.kind === 'box'}
      <div class="field box" style="{frame} background-color: {safeColor(field.color)};"></div>
    {:else if isTextKind(field.kind)}
      {@const text = shownTexts[index]}
      {@const sizes = fitOptions(field)}
      <div
        class="field text {field.kind}"
        style="{frame} {textStyle(field, design, placeScale(field, data))}"
      >
        {#if field.kind === 'values'}
          {@const label = labelStyle(field, design)}
          {@const rowLabel = rowLabelStyle(field, design)}
          {#if values.length > 0}
            {#if field.layout === 'table'}
              <table
                class="values"
                style="{valuesBlockStyle(field)} {valignStyle(field)}"
                use:room={top(field) ? index : -1}
              >
                <tbody>
                  {#each values as value (value.id)}
                    <tr>
                      <td class="label" style={label}>{value.label}</td>
                      <td class="value" style={spacingStyle(field)}>{value.value}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            {:else}
              <div
                class="values {field.layout === 'column' ? 'column' : 'row'}"
                style="{valuesBlockStyle(field)} {valignStyle(field)}"
                style:--count={values.length}
                use:room={top(field) ? index : -1}
              >
                {#each values as value (value.id)}
                  {#if field.layout === 'column'}
                    <div
                      class="fit"
                      style={spacingStyle(field)}
                      use:fit={{ ...sizes, key: value.value, onfit: report(index) }}
                    >
                      <span style={label}>{value.label}:</span>
                      {value.value}
                    </div>
                  {:else}
                    <div
                      class="fit"
                      style={spacingStyle(field)}
                      use:fit={{ ...sizes, key: value.value, onfit: report(index) }}
                    >
                      <div>{value.value}</div>
                      <div class="label" style={rowLabel}>{value.label}</div>
                    </div>
                  {/if}
                {/each}
              </div>
            {/if}
          {/if}
        {:else if field.kind === 'place'}
          {@const parts = placeStyles(field)}
          <div
            class="fit"
            style="{valignStyle(field)} {spacingStyle(field)}"
            use:fit={{ ...sizes, key: `${text}/${data.language}`, onfit: report(index) }}
            use:room={top(field) ? index : -1}
          >
            {#if parts.plain}{text}{:else}{place.number}<span style={parts.suffix}>
                {place.suffix}
              </span>{/if}{#if field.word !== undefined}<span style={parts.word}>
                {data.t('certificate.place')}
              </span>{/if}
          </div>
        {:else}
          {#if field.kind === 'signature'}
            <div
              class="line"
              style="border-top: {field.line_width ?? 0.3}mm solid {safeColor(
                field.line_color,
                safeColor(field.color),
              )};"
            ></div>
          {/if}
          {#if text !== ''}
            <div
              class="fit"
              style="{valignStyle(field)} {spacingStyle(field)}"
              use:room={top(field) && field.kind !== 'signature' ? index : -1}
              use:fit={{
                ...sizes,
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
        <div class="field image" style={frame}>
          <img
            {src}
            alt=""
            class:cover={'fit' in field && field.fit === 'cover'}
            style={imageStyle(field)}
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

  .values.row > .fit + .fit {
    border-left: var(--divider, none);
  }

  .values.row .label {
    margin-top: var(--label-gap, 0.5mm);
  }

  table.values {
    border-collapse: collapse;
    flex: none;
  }

  table.values td {
    padding: var(--cell-padding, 0) 0;
    vertical-align: baseline;
  }

  table.values tr + tr td {
    border-top: var(--divider, none);
  }

  table.values td.label {
    width: 40%;
    text-align: left;
  }

  table.values td.value {
    text-align: right;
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
