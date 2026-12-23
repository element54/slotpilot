import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import FirmwareUpdateStatus from './FirmwareUpdateStatus.svelte';
import type { FirmwareUpdate } from './lib/api';
import { translate, type MessageKey, type Params } from './lib/i18n';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

const running: FirmwareUpdate = {
  state: 'running',
  uid: 'A1B2C3',
  this_device: true,
  sent: 512_000,
  total: 1_024_000,
  sending_left_s: 41,
  attempt: 1,
  firmware_before: '0.1.0',
  version: '0.2.0',
  firmware_after: null,
  keep_in_s: null,
  error: null,
  warning: null,
  detail: null,
};

const html = (change: Partial<FirmwareUpdate> = {}, uploading = false) =>
  render(FirmwareUpdateStatus, { props: { t, update: { ...running, ...change }, uploading } }).body;
/** What screen readers are told as it changes. */
const live = (body: string) => /<div role="status">([\s\S]*?)<\/div>/.exec(body)?.[1] ?? '';

describe('how a firmware update stands', () => {
  it('shows percent, bytes and the time left while it is sent', () => {
    const body = html();
    expect(body).toMatch(/<progress max="100" value="50" aria-label="Firmware update"/);
    expect(body).toContain('50 %');
    expect(body).toContain('500 KiB / 1000 KiB');
    expect(body).toContain('about 45 s left');
    expect(body).toContain('takes several minutes');
    expect(body).toContain('connected and powered');
    expect(html({ sending_left_s: null })).not.toContain('left<');
  });

  it('announces the step, not every percent', () => {
    expect(live(html())).toContain('Step 1 of 3');
    expect(live(html())).not.toContain('50 %');
    expect(live(html({ sent: 600_000 }))).toBe(live(html()));
    const trial = { state: 'confirming', keep_in_s: 40, firmware_after: '0.2.0' } as const;
    expect(live(html(trial))).toBe(live(html({ ...trial, keep_in_s: 12 })));
  });

  it('says that sending began again', () => {
    expect(html({ attempt: 2 })).toContain('attempt 2');
    expect(html()).not.toContain('attempt');
  });

  it('goes on without a measure while uploading, checking and restarting', () => {
    for (const body of [html({}, true), html({ sent: 1_024_000 }), html({ state: 'restarting' })]) {
      expect(body).toMatch(/<progress aria-label="Firmware update"/);
      expect(body).toContain('connected and powered');
    }
    expect(html({ state: 'restarting' })).toContain('Step 2 of 3');
  });

  it('counts the trial down', () => {
    const body = html({ state: 'confirming', keep_in_s: 40, firmware_after: '0.2.0' });
    expect(body).toContain('Step 3 of 3');
    expect(body).toContain('in about 40 s');
  });

  it('says how it ended', () => {
    const done = html({ state: 'done', firmware_after: '0.2.0' });
    expect(done).toContain('Done: firmware 0.1.0 → 0.2.0.');
    expect(done).not.toContain('<progress');
    expect(html({ state: 'failed', error: 'rolled_back' })).toContain('came back with firmware');
    expect(html({ state: 'failed', error: 'update_failed' })).toContain('class="error"');
    expect(html({ state: 'idle' })).not.toContain('<section');
  });
});
