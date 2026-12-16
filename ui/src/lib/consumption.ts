// How the race views show fuel and tire wear by driving style: what the
// last lap used, coloured economical or thirsty, and about how many laps
// are left at the pace of the last laps.

import type { MessageKey, Params } from './i18n';
import type { Consumption, Thirst } from './protocol';

export interface ConsumptionText {
  /** The last lap in percent, with one decimal. */
  lap: { key: MessageKey; params: Params };
  thirst: Thirst;
  /** What the colour means, for a title. */
  thirstKey: MessageKey;
  /** About how many laps the tank lasts, or the tires until worn. */
  range: { key: MessageKey; params: Params };
}

export function consumptionText(consumption: Consumption, kind: 'fuel' | 'tires'): ConsumptionText {
  const permille = Math.max(0, Math.round(consumption.last_lap_permille));
  return {
    lap: {
      key: 'consumption.last_lap',
      params: { whole: Math.floor(permille / 10), tenth: permille % 10 },
    },
    thirst: consumption.thirst,
    thirstKey: `consumption.thirst.${consumption.thirst}`,
    range: {
      key: kind === 'fuel' ? 'consumption.fuel_laps' : 'consumption.tire_laps',
      params: { count: consumption.laps_left },
    },
  };
}
