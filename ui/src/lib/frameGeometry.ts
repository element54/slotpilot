// The geometry editors share for frames they move and resize on a page or
// a grid: frames and their edges, the eight handles to resize at, moving
// and resizing in whole units of their own (tenths of a mm, cells of a
// grid) and kept in a room, the arrow keys, and what a pointer takes hold
// of. The certificate design editor (certificateEditor.ts) and the layout
// editor (layoutEditor.ts) build on it, each in its own units. See
// docs/development/ui.md, "Frame geometry".

/** Where a frame is, from the top left corner of what it lies on. */
export interface Frame {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** A point, from the top left corner of what it lies on. */
export interface Point {
  x: number;
  y: number;
}

/** The edges of a frame. */
export interface Edges {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** The room frames stay in, from 0, 0 to its width and height, and the
 * least width and height of a frame, in the same units as the edges. */
export interface Room {
  width: number;
  height: number;
  min: number;
}

/** The handles to resize a frame at: its corners and the middles of its
 * edges, clockwise from the top left. */
export const HANDLES = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'] as const;

export type Handle = (typeof HANDLES)[number];

export const clamp = (value: number, low: number, high: number) =>
  Math.min(Math.max(value, low), high);

/** The edges of `frame`. */
export const edgesOf = ({ x, y, width, height }: Frame): Edges => ({
  left: x,
  top: y,
  right: x + width,
  bottom: y + height,
});

/** The frame between `edges`. */
export const frameOf = ({ left, top, right, bottom }: Edges): Frame => ({
  x: left,
  y: top,
  width: right - left,
  height: bottom - top,
});

/** `edges` moved to start at `left`, `top`, their size kept, and kept in
 * `room`. */
export function movedEdges(edges: Edges, left: number, top: number, room: Room): Edges {
  const width = edges.right - edges.left;
  const height = edges.bottom - edges.top;
  const x = clamp(left, 0, room.width - width);
  const y = clamp(top, 0, room.height - height);
  return { left: x, top: y, right: x + width, bottom: y + height };
}

/** `edges` resized at `handle`: the edges the handle moves go where
 * `target` has them, at least `room.min` from the opposite edge and in
 * `room`; the other edges stay. */
export function resizedEdges(edges: Edges, handle: Handle, target: Edges, room: Room): Edges {
  let { left, top, right, bottom } = edges;
  if (handle.includes('w')) left = clamp(target.left, 0, right - room.min);
  if (handle.includes('e')) right = clamp(target.right, left + room.min, room.width);
  if (handle.includes('n')) top = clamp(target.top, 0, bottom - room.min);
  if (handle.includes('s')) bottom = clamp(target.bottom, top + room.min, room.height);
  return { left, top, right, bottom };
}

const ARROWS: Record<string, [number, number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
};

/** The way an arrow key `key` points, one step across and down; `null`
 * for another key. */
export function arrowStep(key: string): [number, number] | null {
  return ARROWS[key] ?? null;
}

/** Where `handle` of `frame` is: a corner or the middle of an edge. */
export function handlePoint(frame: Frame, handle: Handle): Point {
  const x = handle.includes('w')
    ? frame.x
    : handle.includes('e')
      ? frame.x + frame.width
      : frame.x + frame.width / 2;
  const y = handle.includes('n')
    ? frame.y
    : handle.includes('s')
      ? frame.y + frame.height
      : frame.y + frame.height / 2;
  return { x, y };
}

/** Whether `frame` holds `point`, its edges too. */
export const holds = (frame: Frame, { x, y }: Point) =>
  x >= frame.x && x <= frame.x + frame.width && y >= frame.y && y <= frame.y + frame.height;

/** The handle of `frame` nearest to `point`, if it is within `reach` of it
 * across and down (outside the frame too); `null` when none is. Inside the
 * frame the reach is at most a quarter of its shorter side, so a small
 * frame can still be grabbed to move it. */
export function handleAt(frame: Frame, point: Point, reach: number): Handle | null {
  const near = holds(frame, point)
    ? Math.min(reach, Math.min(frame.width, frame.height) / 4)
    : reach;
  let found: Handle | null = null;
  let nearest = Infinity;
  for (const handle of HANDLES) {
    const at = handlePoint(frame, handle);
    const [dx, dy] = [Math.abs(point.x - at.x), Math.abs(point.y - at.y)];
    if (dx > near || dy > near) continue;
    const distance = Math.hypot(dx, dy);
    if (distance < nearest) [found, nearest] = [handle, distance];
  }
  return found;
}

/** The index of the frame drawn last that holds `point` (its edges too),
 * `null` when none does; a frame that is `null` (not drawn) holds none. */
export function frameAt(frames: readonly (Frame | null)[], point: Point): number | null {
  for (let index = frames.length - 1; index >= 0; index--) {
    const frame = frames[index];
    if (frame !== null && holds(frame, point)) return index;
  }
  return null;
}

/** What a pointer at `point` takes hold of: a handle of the `selected`
 * frame within `reach`, else the frame drawn last there, to move it;
 * `null` on bare ground. */
export function pickAt(
  frames: readonly (Frame | null)[],
  selected: number | null,
  point: Point,
  reach: number,
): { index: number; handle: Handle | 'move' } | null {
  const frame = selected === null ? null : (frames[selected] ?? null);
  if (selected !== null && frame !== null) {
    const handle = handleAt(frame, point, reach);
    if (handle !== null) return { index: selected, handle };
  }
  const index = frameAt(frames, point);
  return index === null ? null : { index, handle: 'move' };
}

/** The CSS cursor of a handle: the way it resizes. */
export function handleCursor(handle: Handle): string {
  if (handle === 'n' || handle === 's') return 'ns-resize';
  if (handle === 'e' || handle === 'w') return 'ew-resize';
  return handle === 'nw' || handle === 'se' ? 'nwse-resize' : 'nesw-resize';
}
