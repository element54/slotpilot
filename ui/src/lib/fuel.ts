import type { MessageKey } from './i18n';
import type { Fuel } from './protocol';

/** How a tank looks: its colour level and an optional word for its state. */
export function fuelState(fuel: Fuel): {
  level: 'ok' | 'low' | 'empty';
  note: MessageKey | null;
} {
  const level = fuel.empty ? 'empty' : fuel.low ? 'low' : 'ok';
  const note: MessageKey | null = fuel.refuelling
    ? 'fuel.refuelling'
    : fuel.empty
      ? 'fuel.empty'
      : null;
  return { level, note };
}
