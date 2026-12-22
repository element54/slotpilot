import { describe, expect, it } from 'vitest';
import { chaosKey, readyKey, sectorKey, SimKeys, startButtonKey, type SimKey } from './simkeys';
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

describe('startButtonKey', () => {
  it('presses the start button of the simulator with S, by its position', () => {
    expect(startButtonKey('KeyS')).toEqual({ type: 'sim_start_button', button: 0 });
    expect(startButtonKey('KeyA')).toBeNull();
    const keys = new SimKeys();
    const key = (change: Partial<SimKey>): SimKey => ({
      key: 's',
      code: 'KeyS',
      altKey: false,
      shiftKey: false,
      repeat: false,
      ...change,
    });
    expect(keys.keyDown(key({}), ['start_finish'], true)?.message).toEqual({
      type: 'sim_start_button',
      button: 0,
    });
    // Once per press, and not without the right to simulate.
    expect(keys.keyDown(key({ repeat: true }), ['start_finish'], true)?.message).toBeNull();
    expect(keys.keyDown(key({}), ['start_finish'], false)).toBeNull();
  });
});

describe('readyKey', () => {
  it('presses the ready button of the lane by the key’s position in the bottom row', () => {
    expect(readyKey('KeyZ', 4)).toEqual({ type: 'sim_ready', lane: 0 });
    expect(readyKey('Comma', 8)).toEqual({ type: 'sim_ready', lane: 7 });
    expect(readyKey('KeyB', 4)).toBeNull();
    expect(readyKey('KeyA', 8)).toBeNull();
    const keys = new SimKeys();
    const key: SimKey = { key: 'x', code: 'KeyX', altKey: false, shiftKey: false, repeat: false };
    expect(keys.keyDown(key, ['start_finish', 'start_finish'], true)?.message).toEqual({
      type: 'sim_ready',
      lane: 1,
    });
    expect(keys.keyDown(key, ['start_finish', 'start_finish'], false)).toBeNull();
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

describe('keys on race control’s page', () => {
  const key = (part: Partial<SimKey>): SimKey => ({
    key: '',
    code: '',
    altKey: false,
    shiftKey: false,
    repeat: false,
    ...part,
  });
  const points: Refuel[] = ['start_finish', 'sensor', 'zone', 'none'];

  it('passes the sensor with a digit and leaves it when the key comes up', () => {
    const keys = new SimKeys();
    expect(keys.keyDown(key({ key: '2', code: 'Digit2' }), points, true)).toEqual({
      message: { type: 'sim_pass', lane: 1 },
      prevent: false,
    });
    expect(keys.keyUp(key({ key: '2', code: 'Digit2' }), 4)).toEqual({
      type: 'sim_leave',
      lane: 1,
    });
  });

  it('holds a car at its refuel point with Alt and lets it go when the key comes up', () => {
    const keys = new SimKeys();
    const alt = key({ key: '™', code: 'Digit2', altKey: true });
    expect(keys.keyDown(alt, points, true)).toEqual({
      message: { type: 'sim_refuel_enter', lane: 1 },
      prevent: true,
    });
    expect(keys.keyUp(key({ key: '2', code: 'Digit2' }), 4)).toEqual({
      type: 'sim_refuel_exit',
      lane: 1,
    });
    // Alt keys are the simulator's, also where nothing happens.
    expect(keys.keyDown(key({ key: '1', code: 'Digit1', altKey: true }), points, true)).toEqual({
      message: null,
      prevent: false,
    });
  });

  it('presses chaos buttons with Shift and passes timing points with the letter row', () => {
    const keys = new SimKeys();
    const shift = key({ key: '!', code: 'Digit1', shiftKey: true });
    expect(keys.keyDown(shift, points, true)?.message).toEqual({ type: 'sim_chaos', lane: 0 });
    expect(keys.keyDown({ ...shift, repeat: true }, points, true)?.message).toBeNull();
    const sector = key({ key: 'w', code: 'KeyW' });
    expect(keys.keyDown(sector, points, true)?.message).toEqual({ type: 'sim_sector', lane: 1 });
    expect(keys.keyDown({ ...sector, repeat: true }, points, true)?.message).toBeNull();
  });

  it('takes the lane digits but sends nothing without the right to simulate', () => {
    const keys = new SimKeys();
    expect(keys.keyDown(key({ key: '1', code: 'Digit1' }), points, false)).toEqual({
      message: null,
      prevent: false,
    });
    // Without the right, Shift with a digit and the letters are left to
    // the shortcuts.
    const shift = key({ key: '!', code: 'Digit1', shiftKey: true });
    expect(keys.keyDown(shift, points, false)).toBeNull();
    expect(keys.keyDown(key({ key: 'q', code: 'KeyQ' }), points, false)).toBeNull();
  });

  it('leaves other keys to the shortcuts', () => {
    const keys = new SimKeys();
    expect(keys.keyDown(key({ key: 'd', code: 'KeyD' }), points, true)).toBeNull();
    expect(keys.keyDown(key({ key: '5', code: 'Digit5' }), points, true)).toBeNull();
    expect(keys.keyDown(key({ key: 'y', code: 'KeyY' }), points, true)).toBeNull();
    expect(keys.keyUp(key({ key: 's', code: 'KeyS' }), 4)).toBeNull();
  });
});
