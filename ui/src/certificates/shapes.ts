// Drawings the certificate designs compute rather than spell out: the
// sunburst of the retro poster and the confetti of the kids' design. All
// in millimetres of the A4 page or of the drawing's own viewBox;
// deterministic, so every print looks the same.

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

interface Confetto {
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
