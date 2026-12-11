// Drawings the certificate designs compute rather than spell out: the
// laurel of the classic design, the sunburst of the retro poster and the
// confetti of the kids' design. All in millimetres of the A4 page or of
// the drawing's own viewBox; deterministic, so every print looks the same.

export interface Leaf {
  x: number;
  y: number;
  rx: number;
  ry: number;
  /** Rotation in degrees. */
  angle: number;
  /** The lighter shade on the outside of the branch. */
  light: boolean;
}

/** Two branches along a circle round (32, 25) in a 64 × 52 box, leaves
 * along the stem pointing upward: the stems as point lists and the leaves. */
export function laurel(): { stems: string[]; leaves: Leaf[]; buds: Leaf[] } {
  const cx = 32;
  const cy = 25;
  const r = 21;
  const stems: string[] = [];
  const leaves: Leaf[] = [];
  const buds: Leaf[] = [];
  for (const side of [-1, 1]) {
    const points = Array.from({ length: 29 }, (_, i) => {
      const a = -62 + i * 5.2;
      const rad = (a * Math.PI) / 180;
      return { x: cx + side * r * Math.cos(rad), y: cy + r * Math.sin(rad), a };
    });
    stems.push(points.map((p) => `${p.x.toFixed(2)},${p.y.toFixed(2)}`).join(' '));
    for (let i = 0; i < 28; i += 2) {
      const p = points[i];
      const s = 0.75 + 0.45 * (i / 28);
      for (const k of [1, -1]) {
        leaves.push({
          x: p.x,
          y: p.y,
          rx: 0.95 * s,
          ry: 2.3 * s,
          angle: side * p.a + k * 38,
          light: k * side === 1,
        });
      }
    }
    const top = points[0];
    buds.push({ x: top.x, y: top.y, rx: 0.8, ry: 2, angle: side * -62, light: false });
  }
  return { stems, leaves, buds };
}

/** Every other ray of a sunburst of `count` rays round (cx, cy), as
 * triangles reaching to `reach`. */
export function sunburst(cx: number, cy: number, reach: number, count = 36): string[] {
  const rays: string[] = [];
  for (let i = 0; i < count; i += 2) {
    const a0 = (i / count) * 2 * Math.PI;
    const a1 = ((i + 1) / count) * 2 * Math.PI;
    const at = (a: number) =>
      `${(cx + reach * Math.cos(a)).toFixed(2)},${(cy + reach * Math.sin(a)).toFixed(2)}`;
    rays.push(`${cx},${cy} ${at(a0)} ${at(a1)}`);
  }
  return rays;
}

export interface Confetto {
  shape: 'dot' | 'strip' | 'squiggle' | 'triangle';
  x: number;
  y: number;
  /** The radius of a dot, else unused. */
  size: number;
  angle: number;
  colour: string;
}

/** Confetti in the free areas of the page (x0, y0, x1, y1 in mm), about
 * one piece per 140 mm², from a fixed seed. */
export function confetti(
  zones: readonly (readonly [number, number, number, number])[],
  colours: readonly string[],
): Confetto[] {
  let seed = 7;
  const random = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  const pieces: Confetto[] = [];
  for (const [x0, y0, x1, y1] of zones) {
    const n = Math.round(((x1 - x0) * (y1 - y0)) / 140);
    for (let i = 0; i < n; i++) {
      const x = x0 + random() * (x1 - x0);
      const y = y0 + random() * (y1 - y0);
      const colour = colours[Math.floor(random() * colours.length)];
      const angle = random() * 360;
      const kind = random();
      const shape =
        kind < 0.35 ? 'dot' : kind < 0.65 ? 'strip' : kind < 0.85 ? 'squiggle' : 'triangle';
      pieces.push({ shape, x, y, size: shape === 'dot' ? 0.8 + random() : 0, angle, colour });
    }
  }
  return pieces;
}
