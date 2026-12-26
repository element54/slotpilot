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
    boxStyle,
    designFontCss,
    fieldImage,
    fieldText,
    fieldTops,
    fieldValues,
    fitOptions,
    frameStyle,
    imageFrame,
    imageStyle,
    labelStyle,
    placeParts,
    placeScale,
    placeStyles,
    rotateStyle,
    rowLabelStyle,
    runsOut,
    safeColor,
    savedRoom,
    drawnScale,
    shapeStyle,
    spacingStyle,
    textStyle,
    valignStyle,
    valueColumns,
    valueIcon,
    valueLook,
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
      // The page may be drawn smaller as a whole (a preview, a narrow
      // window): what is measured counts at its full size.
      const drawn = node.closest('.page')?.getBoundingClientRect().width ?? 0;
      const scale = drawnScale(drawn, size.width * mmToPx);
      const free = savedRoom(
        field.getBoundingClientRect().height / scale,
        node.getBoundingClientRect().height / scale,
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
          // The block of text in the field: the values' block, else the
          // text itself.
          const block = node.closest<HTMLElement>('.values-box') ?? node;
          const over = runsOut({
            field: field.clientHeight,
            top: block.offsetTop,
            height: block.offsetHeight,
            width: node.clientWidth,
            text: node.scrollWidth,
          });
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
    {@const turned = rotateStyle(field)}
    {#if field.kind === 'line'}
      <div
        class="field line"
        style="{frame} {turned} border-top: {field.thickness}mm solid {safeColor(field.color)};"
      ></div>
    {:else if field.kind === 'box'}
      <div class="field box" style="{frame} {shapeStyle(field)}"></div>
    {:else if isTextKind(field.kind)}
      {@const text = shownTexts[index]}
      {@const sizes = fitOptions(field)}
      {@const boxed = 'box' in field && field.box !== undefined}
      {@const box = 'box' in field && 'color' in field ? boxStyle(field.box, field.color) : ''}
      <div
        class="field text {field.kind}"
        style="{frame} {turned} {textStyle(field, design, placeScale(field, data))}"
      >
        {#if field.kind === 'values'}
          {@const label = labelStyle(field, design)}
          {@const rowLabel = rowLabelStyle(field, design)}
          {#if values.length > 0}
            <div
              class="values-box"
              class:boxed
              style="{box} {valignStyle(field)}"
              use:room={top(field) ? index : -1}
            >
              {#if field.layout === 'table'}
                <table class="values" style={valuesBlockStyle(field)}>
                  <tbody>
                    {#each values as value (value.id)}
                      {@const look = valueLook(field, value.id)}
                      <tr>
                        <td class="label" style="{label} {look.label}">{value.label}</td>
                        <td class="value" style="{spacingStyle(field)} {look.value}">
                          {value.value}
                        </td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              {:else}
                <div
                  class="values {field.layout === 'column' ? 'column' : 'row'}"
                  style="{valuesBlockStyle(field)} grid-template-columns: {valueColumns(
                    field,
                    values,
                  )};"
                >
                  {#each values as value (value.id)}
                    {@const look = valueLook(field, value.id)}
                    <!-- The cell draws the value's box; the value is fitted
                         inside it, so a slanted box sticking out of the
                         cell does not count as the value's width. -->
                    {#if field.layout === 'column'}
                      <div class="cell" class:boxed={field.cell !== undefined} style={look.cell}>
                        <div
                          class="fit"
                          style="{spacingStyle(field)} {look.value}"
                          use:fit={{ ...sizes, key: value.value, onfit: report(index) }}
                        >
                          <span style="{label} {look.label}">{value.label}:</span>
                          {value.value}
                        </div>
                      </div>
                    {:else}
                      {@const icon = valueIcon(field, value.id, design, origin)}
                      <div class="cell" class:boxed={field.cell !== undefined} style={look.cell}>
                        <div
                          class="fit"
                          style="{spacingStyle(field)} {look.value}"
                          use:fit={{ ...sizes, key: value.value, onfit: report(index) }}
                        >
                          {#if icon !== null && !failed.includes(icon)}
                            <img
                              class="icon"
                              src={icon}
                              alt=""
                              style="width: {field.icon_size}mm; height: {field.icon_size}mm;"
                              onerror={() => (failed = [...failed, icon])}
                            />
                          {/if}
                          {#if field.label_above}
                            <div class="label above" style="{rowLabel} {look.label}">
                              {value.label}
                            </div>
                          {/if}
                          <div>{value.value}</div>
                          {#if !field.label_above}
                            <div class="label" style="{rowLabel} {look.label}">{value.label}</div>
                          {/if}
                        </div>
                      </div>
                    {/if}
                  {/each}
                </div>
              {/if}
            </div>
          {/if}
        {:else if field.kind === 'place'}
          {@const parts = placeStyles(field)}
          <div
            class="fit"
            style="{valignStyle(field)} {boxed ? '' : spacingStyle(field)}"
            use:fit={{ ...sizes, key: `${text}/${data.language}`, onfit: report(index) }}
            use:room={top(field) ? index : -1}
          >
            <span class:boxed style={boxed ? `${box} ${spacingStyle(field)}` : ''}>
              {#if parts.plain}{text}{:else}{place.number}<span style={parts.suffix}>
                  {place.suffix}
                </span>{/if}{#if field.word !== undefined}<span style={parts.word}>
                  {data.t('certificate.place')}
                </span>{/if}
            </span>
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
              style="{valignStyle(field)} {boxed ? '' : spacingStyle(field)}"
              use:room={top(field) && field.kind !== 'signature' ? index : -1}
              use:fit={{
                ...sizes,
                breaks: field.kind === 'text',
                key: text,
                onfit: report(index),
              }}
            >
              {#if boxed}<span class="boxed" style="{box} {spacingStyle(field)}">
                  {text}
                </span>{:else}{text}{/if}
            </div>
          {/if}
        {/if}
      </div>
    {:else}
      {@const src = imageOf(field)}
      {#if src !== null}
        {@const framed = imageFrame(field)}
        <div class="field image" style="{frame} {turned}">
          {#if framed === null}
            <img
              {src}
              alt=""
              class:cover={'fit' in field && field.fit === 'cover'}
              style={imageStyle(field)}
              onerror={() => (failed = [...failed, src])}
            />
          {:else}
            <div class="shape" style={framed.shape}>
              <img
                class="inside"
                {src}
                alt=""
                class:cover={'fit' in field && field.fit === 'cover'}
                style="{imageStyle(field)} {framed.image}"
                onerror={() => (failed = [...failed, src])}
              />
            </div>
            <div class="outline" style={framed.border}></div>
          {/if}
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
    column-gap: var(--cell-gap, 0);
  }

  /* A box behind what the element holds: its fill, border and corners,
     slanted about its middle. */
  .boxed {
    position: relative;
    isolation: isolate;
    box-sizing: border-box;
  }

  .boxed::before {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
    background: var(--box-fill, transparent);
    border: var(--box-border, none);
    border-radius: var(--box-radius, 0);
    transform: skewX(var(--box-skew, 0deg));
  }

  span.boxed {
    display: inline-block;
    max-width: 100%;
    white-space: inherit;
  }

  .values-box {
    width: 100%;
    margin-block: auto;
  }

  .values-box > .values {
    margin-block: 0;
  }

  .values .cell {
    min-width: 0;
  }

  .values .icon {
    display: block;
    margin: 0 auto 0.5mm;
    object-fit: contain;
  }

  .values.row .label.above {
    margin-top: 0;
    margin-bottom: var(--label-gap, 0.5mm);
  }

  .values.row > .cell + .cell {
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

  /* A frame round an image: the shape cuts it (slanted, round), the
     outline lies over it. */
  .image .shape,
  .image .outline {
    position: absolute;
    inset: 0;
    box-sizing: border-box;
  }

  .image .shape {
    overflow: hidden;
    background: var(--box-fill, transparent);
    border-radius: var(--box-radius, 0);
  }

  .image img.inside {
    position: absolute;
  }
</style>
