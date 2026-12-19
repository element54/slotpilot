import { describe, expect, it } from 'vitest';
import { blockOptions } from '../views/options';
import { allCardParts, laneCardParts, laneCardsSettings } from './laneCards';

describe('the settings of the block lane-cards', () => {
  it('shows every part of a card without settings, as the TV big screen does', () => {
    expect(laneCardParts(blockOptions(laneCardsSettings, {}))).toEqual(allCardParts);
    expect(allCardParts).toEqual({ pictures: true, tiles: true, gauges: true });
  });

  it('leaves out each part switched off', () => {
    const options = blockOptions(laneCardsSettings, { pictures: false, gauges: false });
    expect(laneCardParts(options)).toEqual({ pictures: false, tiles: true, gauges: false });
  });
});
