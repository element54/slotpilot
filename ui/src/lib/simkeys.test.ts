import { describe, expect, it } from 'vitest';
import { chaosKey, sectorKey, SimKeys } from './simkeys';
import type { Refuel } from './protocol';

describe('SimKeys', () => {
  it('reaches the sensor on key down and leaves it on key up', () => {
    const keys = new SimKeys();
    expect(keys.down('2', 4)).toEqual({ type: 'sim_pass', lane: 1 });
    expect(keys.up('2', 4)).toEqual({ type: 'sim_leave', lane: 1 });
  });

  it('ignores key repeats while a key is held', () => {
    const keys = new SimKeys();
    keys.down('1', 2);
    expect(keys.down('1', 2)).toBeNull();
    expect(keys.up('1', 2)).not.toBeNull();
    expect(keys.up('1', 2)).toBeNull();
  });

  it('ignores keys that are not lanes of the track', () => {
    const keys = new SimKeys();
    expect(keys.down('3', 2)).toBeNull();
    expect(keys.down('0', 8)).toBeNull();
    expect(keys.down('a', 8)).toBeNull();
    expect(keys.up('3', 2)).toBeNull();
  });

  it('lets every held car leave at once', () => {
    const keys = new SimKeys();
    keys.down('1', 4);
    keys.down('4', 4);
    expect(keys.releaseAll()).toEqual([
      { type: 'sim_leave', lane: 0 },
      { type: 'sim_leave', lane: 3 },
    ]);
    expect(keys.releaseAll()).toEqual([]);
    expect(keys.down('1', 4)).not.toBeNull();
  });
});

describe('sectorKey', () => {
  it('passes the next timing point of the lane by the key’s position', () => {
    expect(sectorKey('KeyQ', 4)).toEqual({ type: 'sim_sector', lane: 0 });
    // Z on a German keyboard, Y on an English one.
    expect(sectorKey('KeyY', 8)).toEqual({ type: 'sim_sector', lane: 5 });
    expect(sectorKey('KeyI', 8)).toEqual({ type: 'sim_sector', lane: 7 });
    expect(sectorKey('KeyR', 3)).toBeNull();
    expect(sectorKey('KeyZ', 8)).toBeNull();
    expect(sectorKey('Digit1', 8)).toBeNull();
  });
});

describe('chaosKey', () => {
  it('presses the chaos button of a lane with Shift and its digit, on any layout', () => {
    // Shift+1 types "!" on most layouts: the key code says which digit.
    expect(chaosKey('Digit1', true, 2)).toEqual({ type: 'sim_chaos', lane: 0 });
    expect(chaosKey('Numpad2', true, 2)).toEqual({ type: 'sim_chaos', lane: 1 });
  });

  it('presses a chaos button without a lane with Shift and 0', () => {
    expect(chaosKey('Digit0', true, 2)).toEqual({ type: 'sim_chaos' });
    expect(chaosKey('Numpad0', true, 2)).toEqual({ type: 'sim_chaos' });
  });

  it('ignores digits without Shift and lanes the track lacks', () => {
    expect(chaosKey('Digit1', false, 2)).toBeNull();
    expect(chaosKey('Digit3', true, 2)).toBeNull();
    expect(chaosKey('KeyA', true, 2)).toBeNull();
  });
});

describe('refuel points', () => {
  const points: Refuel[] = ['sensor', 'zone', 'start_finish', 'none'];

  it("reaches a lane's refuel point with Alt and its digit and leaves it on key up", () => {
    const keys = new SimKeys();
    // Alt+1 types another character on some layouts: the key code says
    // which digit.
    expect(keys.refuelDown('Digit1', points)).toEqual({ type: 'sim_refuel_enter', lane: 0 });
    expect(keys.refuelDown('Digit1', points)).toBeNull();
    expect(keys.refuelDown('Numpad2', points)).toEqual({ type: 'sim_refuel_enter', lane: 1 });
    expect(keys.refuelUp('Digit1')).toEqual({ type: 'sim_refuel_exit', lane: 0 });
    expect(keys.refuelUp('Digit1')).toBeNull();
    expect(keys.releaseAll()).toEqual([{ type: 'sim_refuel_exit', lane: 1 }]);
  });

  it('does nothing on lanes that refuel at start/finish or not at all', () => {
    const keys = new SimKeys();
    expect(keys.refuelDown('Digit3', points)).toBeNull();
    expect(keys.refuelDown('Digit4', points)).toBeNull();
    expect(keys.refuelDown('Digit5', points)).toBeNull();
    expect(keys.refuelDown('KeyA', points)).toBeNull();
    expect(keys.refuelUp('Digit3')).toBeNull();
  });

  it('keeps a pass and a refuel point of the same lane apart', () => {
    const keys = new SimKeys();
    keys.down('1', 4);
    expect(keys.refuelUp('Digit1')).toBeNull();
    expect(keys.up('1', 4)).toEqual({ type: 'sim_leave', lane: 0 });
  });
});
