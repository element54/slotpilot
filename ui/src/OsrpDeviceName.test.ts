import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import OsrpDeviceName from './OsrpDeviceName.svelte';
import type { Api, ControllerDevice } from './lib/api';
import { translate, type MessageKey, type Params } from './lib/i18n';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

/** A device as the OSC firmware on an ESP32-S3 describes itself. */
const device: ControllerDevice = {
  uid: '7C1F0A93D2E4',
  name: 'Basement',
  board: 'esp32-s3',
  firmware: '0.1.0',
  proto: '1.0',
  boot: '5D21A7F0',
  transport: 'serial',
  port: '/dev/ttyACM0',
  address: null,
  trial: false,
  cfg: null,
  foreign_cfg: false,
  found_cfg: null,
  capabilities: [
    { name: 'io', fields: [] },
    { name: 'settings', fields: [] },
    { name: 'update', fields: ['max=2031616'] },
  ],
  settings: [],
  settings_error: null,
  update_max: 2_031_616,
};

const html = (
  change: Partial<ControllerDevice> = {},
  { mayChange = true, draft = null as string | null } = {},
) =>
  render(OsrpDeviceName, {
    props: {
      api: {} as Api,
      t,
      device: { ...device, ...change },
      link: null,
      mayChange,
      draft,
      onnamed: async () => {},
      onloginchange: () => {},
    },
  }).body;

const rename = /<button type="button"[^>]*aria-label="Rename"[^>]*?( disabled(="")?)?>/;

describe('the name of an OSRP device', () => {
  it('can be changed on a device with the capabilities of the current OSRP', () => {
    const body = html();
    expect(body).toContain('Basement');
    expect(rename.exec(body)?.[1]).toBeUndefined();
    expect(body).toMatch(rename);
    expect(body).toContain('aria-label="Help: Name"');
  });

  it('can be changed on any device, whatever it reports or holds', () => {
    // Every device takes `NAME`, if only to say that it cannot store one.
    expect(html({ capabilities: [], name: '' })).toMatch(rename);
    expect(html({ cfg: 'club2', foreign_cfg: true })).toMatch(rename);
  });

  it('has icons with a name for its actions', () => {
    const typing = html({}, { draft: 'Track' });
    expect(typing).toMatch(/<button type="submit"[^>]*aria-label="Save name"/);
    expect(typing).toMatch(/<button type="button"[^>]*aria-label="Cancel"/);
  });

  it('stays as it is while nothing may be changed', () => {
    expect(rename.exec(html({}, { mayChange: false }))?.[1]).toBeDefined();
    const saving = /<button type="submit"[^>]* disabled/;
    expect(html({}, { draft: 'Track', mayChange: false })).toMatch(saving);
    expect(html({}, { draft: 'Track' })).not.toMatch(saving);
  });
});
