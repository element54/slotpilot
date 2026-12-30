import { render } from 'svelte/server';
import { afterEach, describe, expect, it, vi } from 'vitest';
import AfterStart from './AfterStart.svelte';
import type { Connection } from './lib/connection.svelte';
import { translate, type MessageKey, type Params } from './lib/i18n';
import { menuPresets } from './lib/menuPresets.svelte';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

/** The field as HTML on a race page in `state`, with `stored` kept in the
 * browser. */
function html(state: string, stored: string | null = null, counting = false): string {
  vi.stubGlobal('localStorage', { getItem: () => stored });
  const connection = {
    snapshot: { kind: 'race', state, meeting: null, start_lights: { counting } },
    refusals: 0,
    connected: true,
  } as unknown as Connection;
  return render(AfterStart, { props: { connection, t } }).body;
}

const preset = (slug: string, name: string) => ({ slug, name, settings: {}, in_menu: false });
const chosen = (body: string) => /<option[^>]* selected[^>]*>([^<]*)</.exec(body)?.[1];

afterEach(() => {
  menuPresets.put([]);
  vi.unstubAllGlobals();
});

describe('the field for what shows after the start', () => {
  it('offers to stay and every preset, also one not in the menu, and nothing else', () => {
    menuPresets.put([preset('hall', 'Hall screen'), preset('tv', 'TV left')]);
    const body = html('setup');
    expect(body).toContain('Show after the start');
    expect(chosen(body)).toBe('Stay here');
    expect([...body.matchAll(/<option[^>]*>([^<]*)</g)].map((option) => option[1])).toEqual([
      'Stay here',
      'Hall screen',
      'TV left',
    ]);
    expect(body).not.toContain('<a ');
  });

  it('says without any preset where one is saved, but not before they are loaded', () => {
    menuPresets.put([]);
    const body = html('setup');
    expect(body).toContain('<select');
    expect(body).toMatch(/<a href="[^"]+"[^>]*>Set up a display</);
    menuPresets.loaded = false;
    expect(html('setup')).not.toContain('Set up a display');
  });

  it('shows to stay for a race view kept from before', () => {
    menuPresets.put([preset('hall', 'Hall screen')]);
    expect(chosen(html('setup', 'view:slotpilot-tower'))).toBe('Stay here');
  });

  it('shows what this browser kept, and to stay once that preset is gone', () => {
    menuPresets.put([preset('hall', 'Clubhouse')]);
    expect(chosen(html('setup', 'preset:hall'))).toBe('Clubhouse');
    menuPresets.put([]);
    expect(chosen(html('setup', 'preset:hall'))).toBe('Stay here');
  });

  it('is there only while Start is', () => {
    expect(html('between_runs')).toContain('<select');
    for (const state of ['running', 'paused', 'metre_laps', 'over']) {
      expect(html(state), state).not.toContain('<select');
    }
    expect(html('setup', null, true)).not.toContain('<select');
  });
});
