import { describe, expect, it } from 'vitest';
import { confetti, laurel, sunburst } from './shapes';

describe('certificate drawings', () => {
  it('draws a laurel of two branches', () => {
    const { stems, leaves, buds } = laurel();
    expect(stems).toHaveLength(2);
    expect(buds).toHaveLength(2);
    expect(leaves).toHaveLength(56);
    expect(leaves.filter((leaf) => leaf.light)).toHaveLength(28);
  });

  it('draws every other ray of a sunburst', () => {
    const rays = sunburst(85, 142, 80);
    expect(rays).toHaveLength(18);
    expect(rays[0].startsWith('85,142 165.00,142.00')).toBe(true);
  });

  it('scatters the same confetti every time, inside the free areas', () => {
    const zones = [
      [18, 18, 52, 60],
      [158, 18, 192, 60],
    ] as const;
    const colours = ['#ef4b4b', '#3a8ee6'];
    const pieces = confetti(zones, colours);
    expect(pieces).toEqual(confetti(zones, colours));
    expect(pieces.length).toBe(Math.round((34 * 42) / 140) * 2);
    for (const piece of pieces) {
      const inside = zones.some(
        ([x0, y0, x1, y1]) => piece.x >= x0 && piece.x <= x1 && piece.y >= y0 && piece.y <= y1,
      );
      expect(inside).toBe(true);
      expect(colours).toContain(piece.colour);
    }
  });
});
