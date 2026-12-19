import { describe, expect, it } from 'vitest';
import {
  HANDLES,
  arrowStep,
  edgesOf,
  frameAt,
  frameOf,
  handleAt,
  handleCursor,
  handlePoint,
  holds,
  movedEdges,
  pickAt,
  resizedEdges,
  type Edges,
  type Frame,
} from './frameGeometry';

const frame: Frame = { x: 20, y: 30, width: 50, height: 20 };

describe('frames and their edges', () => {
  it('turns a frame into its edges and back', () => {
    expect(edgesOf(frame)).toEqual({ left: 20, top: 30, right: 70, bottom: 50 });
    expect(frameOf(edgesOf(frame))).toEqual(frame);
  });

  it('holds a point inside and on the edges', () => {
    expect(holds(frame, { x: 20, y: 30 })).toBe(true);
    expect(holds(frame, { x: 70, y: 50 })).toBe(true);
    expect(holds(frame, { x: 70.1, y: 40 })).toBe(false);
  });
});

describe('moving and resizing in whole units', () => {
  const room = { width: 12, height: 12, min: 1 };
  const edges: Edges = { left: 2, top: 3, right: 6, bottom: 5 };

  it('moves to a place and keeps the size inside the room', () => {
    expect(movedEdges(edges, 4, 1, room)).toEqual({ left: 4, top: 1, right: 8, bottom: 3 });
    expect(movedEdges(edges, 10, -3, room)).toEqual({ left: 8, top: 0, right: 12, bottom: 2 });
  });

  it('moves only the edges a handle moves', () => {
    const target: Edges = { left: 1, top: 2, right: 7, bottom: 8 };
    expect(resizedEdges(edges, 'nw', target, room)).toEqual({
      left: 1,
      top: 2,
      right: 6,
      bottom: 5,
    });
    expect(resizedEdges(edges, 'e', target, room)).toEqual({ ...edges, right: 7 });
    expect(resizedEdges(edges, 's', target, room)).toEqual({ ...edges, bottom: 8 });
    expect(resizedEdges(edges, 'sw', target, room)).toEqual({ ...edges, left: 1, bottom: 8 });
  });

  it('keeps the least size and the room when resizing', () => {
    const far: Edges = { left: 9, top: 9, right: -4, bottom: -4 };
    expect(resizedEdges(edges, 'w', far, room)).toEqual({ ...edges, left: 5 });
    expect(resizedEdges(edges, 'e', far, room)).toEqual({ ...edges, right: 3 });
    expect(resizedEdges(edges, 'n', far, room)).toEqual({ ...edges, top: 4 });
    expect(resizedEdges(edges, 's', far, room)).toEqual({ ...edges, bottom: 4 });
    const out: Edges = { left: -5, top: -5, right: 20, bottom: 20 };
    expect(resizedEdges(edges, 'nw', out, room)).toEqual({ ...edges, left: 0, top: 0 });
    expect(resizedEdges(edges, 'se', out, room)).toEqual({ ...edges, right: 12, bottom: 12 });
  });

  it('steps by the arrow keys', () => {
    expect(arrowStep('ArrowLeft')).toEqual([-1, 0]);
    expect(arrowStep('ArrowRight')).toEqual([1, 0]);
    expect(arrowStep('ArrowUp')).toEqual([0, -1]);
    expect(arrowStep('ArrowDown')).toEqual([0, 1]);
    expect(arrowStep('Enter')).toBeNull();
  });
});

describe('hits and handles', () => {
  it('puts the handles at the corners and the middles of the edges', () => {
    expect(HANDLES.map((handle) => handlePoint(frame, handle))).toEqual([
      { x: 20, y: 30 },
      { x: 45, y: 30 },
      { x: 70, y: 30 },
      { x: 70, y: 40 },
      { x: 70, y: 50 },
      { x: 45, y: 50 },
      { x: 20, y: 50 },
      { x: 20, y: 40 },
    ]);
  });

  it('finds the nearest handle within reach, also outside the frame', () => {
    expect(handleAt(frame, { x: 21, y: 31 }, 2)).toBe('nw');
    expect(handleAt(frame, { x: 71.9, y: 40 }, 2)).toBe('e');
    expect(handleAt(frame, { x: 40, y: 40 }, 2)).toBeNull();
    const small: Frame = { x: 10, y: 10, width: 2, height: 2 };
    expect(handleAt(small, { x: 11, y: 11 }, 3)).toBeNull();
  });

  it('finds the frame drawn last at a point, and skips frames not there', () => {
    const frames: (Frame | null)[] = [{ x: 0, y: 0, width: 100, height: 100 }, frame, null];
    expect(frameAt(frames, { x: 30, y: 35 })).toBe(1);
    expect(frameAt(frames, { x: 5, y: 5 })).toBe(0);
    expect(frameAt(frames, { x: 500, y: 5 })).toBeNull();
  });

  it('picks a handle of the selected frame first, else the frame to move', () => {
    const frames: (Frame | null)[] = [frame, { x: 60, y: 45, width: 20, height: 10 }, null];
    expect(pickAt(frames, 0, { x: 70, y: 50 }, 2)).toEqual({ index: 0, handle: 'se' });
    expect(pickAt(frames, null, { x: 70, y: 50 }, 2)).toEqual({ index: 1, handle: 'move' });
    expect(pickAt(frames, 2, { x: 30, y: 40 }, 2)).toEqual({ index: 0, handle: 'move' });
    expect(pickAt(frames, 0, { x: 150, y: 150 }, 2)).toBeNull();
  });

  it('shows the way a handle resizes as the cursor', () => {
    expect(handleCursor('n')).toBe('ns-resize');
    expect(handleCursor('w')).toBe('ew-resize');
    expect(handleCursor('se')).toBe('nwse-resize');
    expect(handleCursor('ne')).toBe('nesw-resize');
  });
});
