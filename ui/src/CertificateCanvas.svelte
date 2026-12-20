<script lang="ts">
  // The page of a certificate design to edit: the design drawn as print
  // draws it (OwnDesign), scaled to the width there is, with a frame on
  // each field. A field is selected by a click or by Tab, moved by
  // dragging it or with the arrow keys, resized at its eight handles and
  // removed with Delete; the page only tells (onframe, onremove), the
  // editor changes its draft. A text that runs out of its field with the
  // sample data is marked. Hits, handles and geometry are in
  // lib/certificateEditor.ts; see docs/development/ui.md, "The
  // certificate page".

  import { tick } from 'svelte';
  import type { CertificateDesignDetail } from './lib/api';
  import {
    HANDLES,
    dragFrame,
    frameLabel,
    handleCursor,
    handlePoint,
    nudgeFrame,
    pickAt,
    pxToMm,
    type Frame,
    type Handle,
  } from './lib/certificateEditor';
  import { pageSize } from './lib/certificateDesign/validate';
  import OwnDesign from './certificates/OwnDesign.svelte';
  import type { DesignProps } from './certificates/props';

  interface Props extends DesignProps {
    /** The design to draw, a draft's with `blob:` addresses too
     * (`draftDetail`). */
    design: CertificateDesignDetail;
    /** The index of the selected field, `null` for none. */
    selected?: number | null;
    /** The page's origin, the only one a `blob:` address may have. */
    origin?: string;
    /** A field moved or resized, while it is dragged and per arrow key:
     * its new frame in mm. */
    onframe?: (index: number, frame: Frame, top: number) => void;
    /** Delete pressed on a field. */
    onremove?: (index: number) => void;
    /** The fields whose text runs out of them, whenever that changes. */
    onoverflow?: (fields: number[]) => void;
  }

  let {
    design,
    selected = $bindable(null),
    origin = location.origin,
    onframe,
    onremove,
    onoverflow,
    ...data
  }: Props = $props();

  const id = $props.id();
  /** CSS pixels per mm at a scale of 1. */
  const CSS_PX_PER_MM = 96 / 25.4;
  /** Room around the page, so the handles on its edges show whole. */
  const MARGIN = 12;
  /** How far from a handle a pointer still takes it, in pixels. */
  const REACH = { mouse: 7, touch: 16 };
  /** How far a pointer moves before a press becomes a drag, in pixels. */
  const SLOP = { mouse: 3, touch: 8 };

  let width = $state(0);
  let buttons = $state<HTMLButtonElement[]>([]);
  let overflowing = $state<number[]>([]);
  let cursor = $state('default');

  const page = $derived(design.design.page);
  const size = $derived(pageSize(page));
  /** Where each field starts down the page as drawn, in mm. */
  let tops = $state<number[]>([]);
  /** The fields where they are drawn: a field following another at the
   * place it follows to. */
  const fields = $derived(
    design.design.fields.map((field, index) => ({ ...field, y: tops[index] ?? field.y ?? 0 })),
  );
  /** Pixels on the screen per mm. */
  const scale = $derived(Math.max(0, width - 2 * MARGIN) / size.width);
  const over = $derived(overflowing.filter((index) => index < fields.length));
  const chosen = $derived(selected !== null && selected < fields.length ? selected : null);

  $effect(() => {
    onoverflow?.(over);
  });

  /** A press on the page: what it holds and where it began. */
  let drag: {
    pointer: number;
    index: number;
    handle: Handle | 'move';
    start: Frame;
    x: number;
    y: number;
    slop: number;
    moving: boolean;
    last: Frame;
  } | null = null;

  const frameOf = ({ x, y, width, height }: Frame): Frame => ({ x, y, width, height });
  const same = (a: Frame, b: Frame) =>
    a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height;
  const kind = (pointer: PointerEvent) => (pointer.pointerType === 'mouse' ? 'mouse' : 'touch');

  /** The pointer's place on the page in mm. */
  function pointOf(event: PointerEvent, layer: HTMLElement) {
    const box = layer.getBoundingClientRect();
    return {
      x: pxToMm(event.clientX - box.left - MARGIN, scale),
      y: pxToMm(event.clientY - box.top - MARGIN, scale),
    };
  }

  function select(index: number | null) {
    selected = index;
    if (index !== null) buttons[index]?.focus({ preventScroll: true });
  }

  function change(index: number, frame: Frame) {
    if (drag !== null) drag.last = frame;
    onframe?.(index, frame, fields[index]?.y ?? frame.y);
  }

  function pointerdown(event: PointerEvent) {
    if (event.button !== 0 || !event.isPrimary || drag !== null) return;
    const layer = event.currentTarget as HTMLElement;
    const pick = pickAt(fields, chosen, pointOf(event, layer), pxToMm(REACH[kind(event)], scale));
    if (pick === null) {
      selected = null;
      return;
    }
    // Keeps the press from focusing whatever button lies under it.
    event.preventDefault();
    select(pick.index);
    const start = frameOf(fields[pick.index]);
    drag = {
      pointer: event.pointerId,
      index: pick.index,
      handle: pick.handle,
      start,
      x: event.clientX,
      y: event.clientY,
      slop: SLOP[kind(event)],
      moving: pick.handle !== 'move',
      last: start,
    };
    layer.setPointerCapture(event.pointerId);
  }

  function pointermove(event: PointerEvent) {
    const layer = event.currentTarget as HTMLElement;
    if (drag === null) {
      const pick = pickAt(fields, chosen, pointOf(event, layer), pxToMm(REACH[kind(event)], scale));
      cursor =
        pick === null ? 'default' : pick.handle === 'move' ? 'move' : handleCursor(pick.handle);
      return;
    }
    if (event.pointerId !== drag.pointer) return;
    const [dx, dy] = [event.clientX - drag.x, event.clientY - drag.y];
    if (!drag.moving && Math.hypot(dx, dy) < drag.slop) return;
    drag.moving = true;
    const frame = dragFrame(drag.start, drag.handle, dx, dy, scale, page, event.altKey);
    if (!same(frame, drag.last)) change(drag.index, frame);
  }

  function pointerup(event: PointerEvent) {
    if (drag === null || event.pointerId !== drag.pointer) return;
    const layer = event.currentTarget as HTMLElement;
    if (layer.hasPointerCapture(event.pointerId)) layer.releasePointerCapture(event.pointerId);
    drag = null;
  }

  /** A drag the browser broke off (or Escape) puts the field back. */
  function cancel() {
    if (drag === null) return;
    const { index, start, last } = drag;
    drag = null;
    if (!same(start, last)) onframe?.(index, start, fields[index]?.y ?? start.y);
  }

  async function keydown(event: KeyboardEvent, index: number) {
    if (event.key === 'Escape') {
      if (drag !== null) cancel();
      else selected = null;
      event.preventDefault();
      return;
    }
    if (event.key === 'Delete' || event.key === 'Backspace') {
      if (onremove === undefined) return;
      event.preventDefault();
      onremove(index);
      await tick();
      const next = Math.min(index, fields.length - 1);
      select(next < 0 ? null : next);
      return;
    }
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    const frame = nudgeFrame(frameOf(fields[index]), event.key, event.shiftKey, page);
    if (frame === null) return;
    event.preventDefault();
    selected = index;
    if (!same(frame, frameOf(fields[index]))) onframe?.(index, frame, fields[index].y);
  }

  function overflow(index: number, runsOut: boolean) {
    if (runsOut === overflowing.includes(index)) return;
    overflowing = runsOut
      ? [...overflowing, index].sort((a, b) => a - b)
      : overflowing.filter((other) => other !== index);
  }

  const box = (frame: Frame) =>
    `left: ${MARGIN + frame.x * scale}px; top: ${MARGIN + frame.y * scale}px; width: ${frame.width * scale}px; height: ${frame.height * scale}px;`;
</script>

<div class="certificate-canvas" bind:clientWidth={width}>
  {#if scale > 0}
    <div
      class="stage"
      style="width: {size.width * scale + 2 * MARGIN}px; height: {size.height * scale +
        2 * MARGIN}px;"
    >
      <div
        class="page"
        style="left: {MARGIN}px; top: {MARGIN}px; width: {size.width *
          scale}px; height: {size.height * scale}px;"
        aria-hidden="true"
      >
        <div class="scaled" style="transform: scale({scale / CSS_PX_PER_MM});">
          <OwnDesign
            {design}
            {origin}
            {...data}
            onoverflow={overflow}
            onlayout={(next) => (tops = next)}
          />
        </div>
      </div>
      <div
        class="layer"
        role="group"
        aria-label={data.t('certificate.canvas.page')}
        aria-describedby="{id}-help"
        style:cursor
        onpointerdown={pointerdown}
        onpointermove={pointermove}
        onpointerup={pointerup}
        onpointercancel={cancel}
        onlostpointercapture={pointerup}
      >
        {#each fields as field, index (index)}
          <button
            type="button"
            class="frame"
            class:selected={chosen === index}
            class:over={over.includes(index)}
            style={box(field)}
            aria-label={frameLabel(field, data.t, data.language)}
            aria-current={chosen === index ? 'true' : undefined}
            aria-describedby={over.includes(index) ? `${id}-over` : undefined}
            bind:this={buttons[index]}
            onfocus={() => (selected = index)}
            onkeydown={(event) => keydown(event, index)}
          ></button>
        {/each}
        {#if chosen !== null}
          {@const frame = fields[chosen]}
          {#each HANDLES as handle (handle)}
            {@const at = handlePoint(frame, handle)}
            <span
              class="handle"
              style="left: {MARGIN + at.x * scale}px; top: {MARGIN + at.y * scale}px;"
              aria-hidden="true"
            ></span>
          {/each}
        {/if}
      </div>
    </div>
  {/if}
  <p id="{id}-help" class="visually-hidden">{data.t('certificate.canvas.help')}</p>
  <p id="{id}-over" class="visually-hidden">{data.t('certificate.canvas.overflow')}</p>
</div>

<style>
  .certificate-canvas {
    position: relative;
    min-width: 0;
  }

  .stage {
    position: relative;
  }

  /* The paper is white whatever the look, as it prints; what the editor
     draws over it takes the look's colours. */
  .page {
    position: absolute;
    overflow: hidden;
    background: #fff;
    box-shadow: 0 1px 4px rgb(0 0 0 / 25%);
  }

  .scaled {
    transform-origin: top left;
    width: max-content;
  }

  /* Over the page and its margin, so a handle on the page's edge is
     taken too; a press on the bare page still scrolls on a touch screen. */
  .layer {
    position: absolute;
    inset: 0;
  }

  .frame {
    position: absolute;
    box-sizing: border-box;
    padding: 0;
    border: none;
    border-radius: 0;
    background: none;
    outline: 1px dashed color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 0;
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent-fg) 55%, transparent);
    cursor: inherit;
    touch-action: none;
  }

  .frame.selected {
    outline: 2px solid var(--accent);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent-fg) 80%, transparent);
  }

  .frame:focus-visible {
    outline: 3px solid var(--accent);
    outline-offset: 1px;
  }

  /* The text runs out of the field: a red edge and a mark inside its
     corner, clear of the handle there. */
  .frame.over {
    outline-color: var(--button-danger);
    outline-style: solid;
  }

  .frame.over::after {
    content: '!';
    position: absolute;
    top: 7px;
    right: 7px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--button-danger);
    color: var(--button-danger-fg);
    font:
      700 12px/18px system-ui,
      sans-serif;
    text-align: center;
  }

  .handle {
    position: absolute;
    width: 10px;
    height: 10px;
    margin: -5px 0 0 -5px;
    box-sizing: border-box;
    border: 2px solid var(--accent);
    border-radius: 2px;
    background: var(--accent-fg);
    pointer-events: auto;
    touch-action: none;
    cursor: inherit;
  }

  @media (pointer: coarse) {
    .handle {
      width: 16px;
      height: 16px;
      margin: -8px 0 0 -8px;
    }
  }
</style>
