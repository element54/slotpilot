// The settings of the block `lane-cards`, the cards of the TV big screen
// (views/blocks/LaneCards.svelte): which parts of a card show. All are on
// by default, as the TV big screen shows them.

import type { FormDescription, FormValues } from '../form/described';
import { isOn, switchSetting } from './settings';

/** The parts of a lane card a setting switches. */
export interface LaneCardParts {
  /** The driver's photo and the car's image. */
  pictures: boolean;
  /** The tiles of the best lap and the gap, with penalties and pit stops. */
  tiles: boolean;
  /** The tank and the tires. */
  gauges: boolean;
}

/** Every part, as the TV big screen shows a card. */
export const allCardParts: Readonly<LaneCardParts> = { pictures: true, tiles: true, gauges: true };

/** The cards' own settings: a switch per part, all on. */
export const laneCardsSettings: FormDescription = [
  switchSetting('pictures', 'blocks.lane_cards.pictures'),
  switchSetting('tiles', 'blocks.lane_cards.tiles'),
  switchSetting('gauges', 'blocks.lane_cards.gauges'),
];

/** The parts the settings `options` show. */
export function laneCardParts(options: Readonly<FormValues>): LaneCardParts {
  return {
    pictures: isOn(options, 'pictures'),
    tiles: isOn(options, 'tiles'),
    gauges: isOn(options, 'gauges'),
  };
}
