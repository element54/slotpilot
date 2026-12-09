// Drawing round dials in SVG: points, arcs and tick marks. Angles are in
// degrees, clockwise from twelve o'clock, as on a gauge.

const round = (value: number) => Math.round(value * 10) / 10 + 0;

/** The point at `angle` on the circle of radius `r` around `cx`, `cy`. */
export function dialPoint(cx: number, cy: number, r: number, angle: number): [number, number] {
  const radians = (angle * Math.PI) / 180;
  return [round(cx + r * Math.sin(radians)), round(cy - r * Math.cos(radians))];
}

/** An SVG path along the circle from angle `from` clockwise to `to`;
 * empty if the range is. */
export function arcPath(cx: number, cy: number, r: number, from: number, to: number): string {
  if (to <= from) return '';
  const [x1, y1] = dialPoint(cx, cy, r, from);
  const [x2, y2] = dialPoint(cx, cy, r, to);
  const large = to - from > 180 ? 1 : 0;
  return `M${x1} ${y1}A${r} ${r} 0 ${large} 1 ${x2} ${y2}`;
}

/** An SVG path of `count` + 1 tick marks from radius `inner` to `outer`,
 * evenly spread from angle `from` to `to`. */
export function ticksPath(
  cx: number,
  cy: number,
  inner: number,
  outer: number,
  from: number,
  to: number,
  count: number,
): string {
  let path = '';
  for (let index = 0; index <= count; index++) {
    const angle = from + ((to - from) * index) / count;
    const [x1, y1] = dialPoint(cx, cy, inner, angle);
    const [x2, y2] = dialPoint(cx, cy, outer, angle);
    path += `M${x1} ${y1}L${x2} ${y2}`;
  }
  return path;
}
