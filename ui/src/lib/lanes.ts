import type { Lane } from './protocol'

/** The lane's name from the track profile, or `fallback(number)` for
 * lanes without one; lanes count from 1 for people. */
export function laneName(lanes: Lane[], index: number, fallback: (number: number) => string): string {
  return lanes[index]?.name ?? fallback(index + 1)
}
