import { describe, expect, it } from 'vitest';
import type { FirmwareUpdate } from './api';
import { aboutLeft, pageShows, sentPercent, updatePhase, type PageState } from './firmwareUpdate';
import { translate } from './i18n';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

const running: FirmwareUpdate = {
  state: 'running',
  uid: 'A1B2C3',
  this_device: true,
  sent: 400,
  total: 1000,
  sending_left_s: null,
  attempt: 1,
  firmware_before: '0.1.0',
  version: '0.2.0',
  firmware_after: null,
  keep_in_s: null,
  error: null,
  warning: null,
  detail: null,
};
const as = (state: FirmwareUpdate['state'], more: Partial<FirmwareUpdate> = {}) => ({
  ...running,
  state,
  ...more,
});

/** The page of the track profile's device, not connected. */
const gone: PageState['page'] = {
  device: null,
  state: 'updating',
  kind: 'osrp_serial',
  old_firmware: false,
};
const there = { ...gone, state: 'connected', device: {} } as PageState['page'];
const base: PageState = {
  page: gone,
  update: running,
  uploading: false,
  followed: true,
  failed: false,
  firmwareTab: true,
};

describe('updatePhase', () => {
  it('tells every phase apart, from the click to the result', () => {
    expect(updatePhase(null, false)).toBeNull();
    expect(updatePhase(as('idle'), false)).toBeNull();
    expect(updatePhase(as('done'), true)).toBe('uploading');
    expect(updatePhase(running, false)).toBe('sending');
    expect(updatePhase({ ...running, sent: 1000 }, false)).toBe('checking');
    expect(updatePhase(as('restarting'), false)).toBe('restarting');
    expect(updatePhase(as('confirming'), false)).toBe('trial');
    expect(updatePhase(as('done'), false)).toBe('done');
    expect(updatePhase(as('failed'), false)).toBe('failed');
  });
});

describe('sentPercent and aboutLeft', () => {
  it('reaches 100 only at the end', () => {
    expect(sentPercent({ sent: 0, total: 0 })).toBe(0);
    expect(sentPercent({ sent: 999, total: 1000 })).toBe(99);
    expect(sentPercent({ sent: 1000, total: 1000 })).toBe(100);
  });

  it('says a time as roughly as it is known', () => {
    expect(aboutLeft(244, t)).toBe('about 4 min left');
    expect(aboutLeft(90, t)).toBe('about 2 min left');
    expect(aboutLeft(42, t)).toBe('about 45 s left');
    expect(aboutLeft(0, t)).toBe('about 5 s left');
  });
});

describe('what the page of a device shows', () => {
  it('shows only the update while the device is gone for it', () => {
    for (const state of ['running', 'restarting', 'confirming'] as const) {
      const shown = pageShows({ ...base, update: as(state) });
      expect(shown, state).toEqual({ content: 'nothing', update: true, error: false });
    }
  });

  it('keeps the device from the click until the service has the file', () => {
    const update = as('idle', { this_device: false });
    const shown = pageShows({ ...base, page: there, update, uploading: true, followed: false });
    expect(shown).toEqual({ content: 'device', update: true, error: false });
  });

  it('shows it as well when opened in the middle, also where no page can be read', () => {
    const opened = { ...base, followed: false, firmwareTab: false };
    expect(pageShows(opened)).toEqual({ content: 'nothing', update: true, error: false });
    // A device found: the service refuses its page while it is updated.
    expect(pageShows({ ...opened, page: null, failed: true })).toEqual({
      content: 'nothing',
      update: true,
      error: false,
    });
  });

  it('keeps the result while the device comes back, and once it is', () => {
    const failed = as('failed', { error: 'rolled_back' });
    for (const update of [as('done'), failed]) {
      for (const state of ['updating', 'connecting'] as const) {
        const page = { ...gone, state };
        expect(pageShows({ ...base, page, update })).toEqual({
          content: 'reconnecting',
          update: true,
          error: false,
        });
      }
      const back = pageShows({ ...base, page: there, update, firmwareTab: false });
      expect(back).toEqual({ content: 'device', update: true, error: false });
    }
  });

  it('shows a result from before in the firmware tab only', () => {
    const later = { ...base, page: there, update: as('done'), followed: false };
    expect(pageShows(later).update).toBe(true);
    expect(pageShows({ ...later, firmwareTab: false }).update).toBe(false);
  });

  it('still says when the device is really not connected', () => {
    const idle = as('idle', { this_device: false });
    for (const state of ['failed', 'connecting', 'testing'] as const) {
      const page = { ...gone, state };
      const shown = pageShows({ ...base, page, update: idle, followed: false });
      expect(shown, state).toEqual({ content: 'not_connected', update: false, error: false });
    }
    // Lost for good after an update, or while another device is updated.
    const lost = { ...gone, state: 'failed' } as PageState['page'];
    expect(pageShows({ ...base, page: lost, update: as('done') }).content).toBe('not_connected');
    const others = { ...running, this_device: false };
    expect(pageShows({ ...base, page: lost, update: others, followed: false })).toEqual({
      content: 'not_connected',
      update: false,
      error: false,
    });
    expect(pageShows({ ...base, page: null, update: idle, followed: false, failed: true })).toEqual(
      { content: 'nothing', update: false, error: true },
    );
  });

  it('says the other reasons for no device as before', () => {
    const idle = { ...base, update: null, followed: false };
    expect(pageShows({ ...idle, page: null }).content).toBe('loading');
    const old = { ...gone, state: 'failed', old_firmware: true } as PageState['page'];
    expect(pageShows({ ...idle, page: old }).content).toBe('old_firmware');
    const other = { ...gone, state: 'connected', kind: 'simulator' } as PageState['page'];
    expect(pageShows({ ...idle, page: other }).content).toBe('no_osrp');
  });
});
