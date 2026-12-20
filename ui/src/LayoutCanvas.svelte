<script lang="ts">
  // The drag layer of the layout editor, over the real race view in the
  // preview's frame (PreviewFrame.svelte gives it the scale): the lines of
  // the grid and a frame on each block of the variant edited, where the
  // preview drew it. A block is selected by a click or by Tab, moved by
  // dragging it or with the arrow keys, resized at its eight handles (or
  // with Shift and the arrows) and removed with Delete; every change snaps
  // to the lines of the grid as the preview draws it, also rows and columns
  // that fit their content. A block of the palette dropped here lands on
  // the cell under the pointer. A block there is none of is marked. The
  // layer only tells (onblock, onremove, onadd); the editor changes its
  // draft. Pointer positions are turned into CSS pixels of the preview's
  // page by the scale. Hits, handles and snapping are in
  // lib/layoutEditor.ts; see docs/development/ui.md, "The layout editor".
  import { tick } from 'svelte';
  import type { PlacedBlock, Variant, VariantName } from './lib/blockLayouts/format';
  import { HANDLES, handleCursor, handlePoint, type Frame, type Handle } from './lib/frameGeometry';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import {
    blockFrames,
    blockLabel,
    cellAt,
    dragBlock,
    gridOf,
    nudgeBlock,
    PALETTE_DRAG,
    pickBlock,
    type Cell,
    type GridLines,
    type PreviewMeasure,
  } from './lib/layoutEditor';
  import type { PreviewSize } from './lib/preview';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** The variant edited, and its name. */
    name: VariantName;
    variant: Variant;
    /** What the preview measured; `null` before it did. */
    measure: PreviewMeasure | null;
    /** The size of the preview's page, in its CSS pixels. */
    size: PreviewSize;
    /** CSS pixels on the screen per CSS pixel of the preview's page. */
    scale: number;
    /** The index of the selected block, `null` for none. */
    selected?: number | null;
    /** The blocks there is none of, by index. */
    missing?: readonly number[];
    /** A block moved or resized, while it is dragged and per arrow key. */
    onblock: (index: number, block: PlacedBlock) => void;
    /** Delete pressed on a block. */
    onremove: (index: number) => void;
    /** A block of the palette dropped on the cell `cell`. */
    onadd: (type: string, cell: Cell) => void;
  }

  let {
    t,
    language,
    name,
    variant,
    measure,
    size,
    scale,
    selected = $bindable(null),
    missing = [],
    onblock,
    onremove,
    onadd,
  }: Props = $props();

  const id = $props.id();
  /** How far from a handle a pointer still takes it, in screen pixels. */
  const REACH = { mouse: 7, touch: 16 };
  /** How far a pointer moves before a press becomes a drag, in pixels. */
  const SLOP = { mouse: 3, touch: 8 };
  /** The least a frame is drawn, in screen pixels, so that a block in a
   * row or column without size can still be taken. */
  const LEAST = 10;

  let buttons = $state<HTMLButtonElement[]>([]);
  let cursor = $state('default');
  let dropping = $state<Cell | null>(null);

  const blocks = $derived(variant.blocks);
  const grid = $derived(gridOf(measure, name, variant, size));
  const frames = $derived(blockFrames(variant, name, measure, grid));
  const chosen = $derived(selected !== null && selected < blocks.length ? selected : null);

  /** A press on the layer: what it holds and where it began. */
  let drag: {
    pointer: number;
    index: number;
    handle: Handle | 'move';
    start: PlacedBlock;
    grid: GridLines;
    x: number;
    y: number;
    slop: number;
    moving: boolean;
    last: PlacedBlock;
  } | null = null;

  const same = (a: PlacedBlock, b: PlacedBlock) =>
    a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h;
  const kind = (pointer: PointerEvent) => (pointer.pointerType === 'mouse' ? 'mouse' : 'touch');

  /** A point on the screen in CSS pixels of the preview's page. */
  function pointOf(event: { clientX: number; clientY: number }, layer: HTMLElement) {
    const box = layer.getBoundingClientRect();
    return { x: (event.clientX - box.left) / scale, y: (event.clientY - box.top) / scale };
  }

  function select(index: number | null) {
    selected = index;
    if (index !== null) buttons[index]?.focus({ preventScroll: true });
  }

  function change(index: number, block: PlacedBlock) {
    if (drag !== null) drag.last = block;
    onblock(index, block);
  }

  function pointerdown(event: PointerEvent) {
    if (event.button !== 0 || !event.isPrimary || drag !== null) return;
    const layer = event.currentTarget as HTMLElement;
    const pick = pickBlock(frames, chosen, pointOf(event, layer), REACH[kind(event)] / scale);
    if (pick === null) {
      selected = null;
      return;
    }
    // Keeps the press from focusing whatever button lies under it.
    event.preventDefault();
    select(pick.index);
    const start = blocks[pick.index];
    drag = {
      pointer: event.pointerId,
      index: pick.index,
      handle: pick.handle,
      start,
      grid,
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
      const pick = pickBlock(frames, chosen, pointOf(event, layer), REACH[kind(event)] / scale);
      cursor =
        pick === null ? 'default' : pick.handle === 'move' ? 'move' : handleCursor(pick.handle);
      return;
    }
    if (event.pointerId !== drag.pointer) return;
    const [dx, dy] = [event.clientX - drag.x, event.clientY - drag.y];
    if (!drag.moving && Math.hypot(dx, dy) < drag.slop) return;
    drag.moving = true;
    const block = dragBlock(drag.start, drag.handle, dx / scale, dy / scale, drag.grid);
    if (!same(block, drag.last)) change(drag.index, block);
  }

  function pointerup(event: PointerEvent) {
    if (drag === null || event.pointerId !== drag.pointer) return;
    const layer = event.currentTarget as HTMLElement;
    if (layer.hasPointerCapture(event.pointerId)) layer.releasePointerCapture(event.pointerId);
    drag = null;
  }

  /** A drag the browser broke off (or Escape) puts the block back. */
  function cancel() {
    if (drag === null) return;
    const { index, start, last } = drag;
    drag = null;
    if (!same(start, last)) onblock(index, start);
  }

  async function keydown(event: KeyboardEvent, index: number) {
    if (event.key === 'Escape') {
      if (drag !== null) cancel();
      else selected = null;
      event.preventDefault();
      return;
    }
    if (event.key === 'Delete' || event.key === 'Backspace') {
      event.preventDefault();
      onremove(index);
      await tick();
      const next = Math.min(index, blocks.length - 1);
      select(next < 0 ? null : next);
      return;
    }
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    const block = nudgeBlock(blocks[index], event.key, event.shiftKey, variant);
    if (block === null) return;
    event.preventDefault();
    selected = index;
    if (!same(block, blocks[index])) onblock(index, block);
  }

  // ---- blocks of the palette dropped here ----

  const carries = (event: DragEvent) => event.dataTransfer?.types.includes(PALETTE_DRAG) ?? false;

  function dragover(event: DragEvent) {
    if (!carries(event)) return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = 'copy';
    dropping = cellAt(pointOf(event, event.currentTarget as HTMLElement), grid);
  }

  function drop(event: DragEvent) {
    const type = event.dataTransfer?.getData(PALETTE_DRAG) ?? '';
    dropping = null;
    if (type === '') return;
    event.preventDefault();
    onadd(type, cellAt(pointOf(event, event.currentTarget as HTMLElement), grid));
  }

  /** The CSS of `frame` on the layer, at least `LEAST` pixels each way. */
  function box(frame: Frame): string {
    const width = Math.max(frame.width * scale, LEAST);
    const height = Math.max(frame.height * scale, LEAST);
    return `left: ${frame.x * scale}px; top: ${frame.y * scale}px; width: ${width}px; height: ${height}px;`;
  }
</script>

<div
  class="layout-canvas"
  role="group"
  aria-label={t('layout_editor.canvas.label')}
  aria-describedby="{id}-help"
  style:cursor
  onpointerdown={pointerdown}
  onpointermove={pointermove}
  onpointerup={pointerup}
  onpointercancel={cancel}
  onlostpointercapture={pointerup}
  ondragover={dragover}
  ondragleave={() => (dropping = null)}
  ondrop={drop}
>
  <div class="lines" aria-hidden="true">
    {#each grid.columns as [start, end], index (index)}
      <span class="track column" style="left: {start * scale}px; width: {(end - start) * scale}px;"
      ></span>
    {/each}
    {#each grid.rows as [start, end], index (index)}
      <span class="track row" style="top: {start * scale}px; height: {(end - start) * scale}px;"
      ></span>
    {/each}
  </div>
  {#if dropping !== null}
    {@const cell = grid.columns[dropping.x]}
    {@const row = grid.rows[dropping.y]}
    {#if cell && row}
      <span
        class="drop"
        aria-hidden="true"
        style={box({ x: cell[0], y: row[0], width: cell[1] - cell[0], height: row[1] - row[0] })}
      ></span>
    {/if}
  {/if}
  {#each blocks as block, index (index)}
    <button
      type="button"
      class="frame"
      class:selected={chosen === index}
      class:missing={missing.includes(index)}
      style={box(frames[index])}
      aria-label={blockLabel(block, t, language)}
      aria-current={chosen === index ? 'true' : undefined}
      aria-describedby={missing.includes(index) ? `${id}-missing` : undefined}
      bind:this={buttons[index]}
      onfocus={() => (selected = index)}
      onkeydown={(event) => keydown(event, index)}
    ></button>
  {/each}
  {#if chosen !== null && frames[chosen]}
    {#each HANDLES as handle (handle)}
      {@const at = handlePoint(frames[chosen], handle)}
      <span class="handle" style="left: {at.x * scale}px; top: {at.y * scale}px;" aria-hidden="true"
      ></span>
    {/each}
  {/if}
</div>
<p id="{id}-help" class="visually-hidden">{t('layout_editor.canvas.help')}</p>
<p id="{id}-missing" class="visually-hidden">{t('layout_editor.missing')}</p>

<style>
  .layout-canvas {
    position: absolute;
    inset: 0;
    touch-action: none;
  }

  .lines {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }

  /* The tracks of the grid, faintly, so the cells a block snaps to show. */
  .track {
    position: absolute;
    box-sizing: border-box;
  }

  .track.column {
    top: 0;
    bottom: 0;
    border-inline: 1px dotted color-mix(in srgb, var(--accent) 30%, transparent);
  }

  .track.row {
    left: 0;
    right: 0;
    border-block: 1px dotted color-mix(in srgb, var(--accent) 30%, transparent);
  }

  .drop {
    position: absolute;
    box-sizing: border-box;
    border: 2px dashed var(--accent);
    background: color-mix(in srgb, var(--accent) 15%, transparent);
    pointer-events: none;
  }

  .frame {
    position: absolute;
    box-sizing: border-box;
    padding: 0;
    border: none;
    border-radius: 0;
    background: none;
    outline: 1px dashed color-mix(in srgb, var(--accent) 70%, transparent);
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

  /* A block there is none of: a red edge, a hatched field and a mark in
     its corner, clear of the handle there. */
  .frame.missing {
    outline-color: var(--button-danger);
    outline-style: solid;
    background: repeating-linear-gradient(
      -45deg,
      color-mix(in srgb, var(--button-danger) 12%, transparent) 0 8px,
      color-mix(in srgb, var(--button-danger) 4%, transparent) 8px 16px
    );
  }

  .frame.missing::after {
    content: '?';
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
    pointer-events: none;
  }

  @media (pointer: coarse) {
    .handle {
      width: 16px;
      height: 16px;
      margin: -8px 0 0 -8px;
    }
  }
</style>
