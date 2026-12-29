import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import PresetList from './PresetList.svelte';
import type { Preset } from '../lib/api';
import { translate, type MessageKey, type Params } from '../lib/i18n';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

const preset = (slug: string, name: string, in_menu = false) =>
  ({ slug, name, settings: {}, in_menu }) as Preset;

const html = (mayManage: boolean, current: string | null = null) =>
  render(PresetList, {
    props: {
      t,
      presets: [preset('hall', 'Hall', true), preset('pit-lane', 'Pit lane')],
      current,
      mayManage,
      onqr: () => {},
      onedit: () => {},
      onrename: () => {},
      ondelete: () => {},
      onmenu: () => {},
    },
  }).body;

/** The accessible names of the controls that show only an icon, which are
 * their tooltips too. */
const iconNames = (body: string) =>
  [...body.matchAll(/<(?:a|button)\b[^>]*\bicon-only\b[^>]*>/g)].map(([tag]) => {
    const name = /aria-label="([^"]*)"/.exec(tag)?.[1];
    expect(/title="([^"]*)"/.exec(tag)?.[1]).toBe(name);
    return name;
  });

describe('the list of presets', () => {
  it('has an icon with a name for every action of race control', () => {
    const actions = ['Open', 'QR code', 'Edit', 'Rename …', 'Delete'];
    expect(iconNames(html(true))).toEqual([...actions, ...actions]);
  });

  it('opens and shows the code of a preset for everyone, no more', () => {
    const body = html(false);
    expect(iconNames(body)).toEqual(['Open', 'QR code', 'Open', 'QR code']);
    expect(body).not.toContain('checkbox');
  });

  it('opens a preset by a link', () => {
    expect(html(false)).toMatch(/<a\b[^>]*href="\/preset\/pit-lane"/);
  });

  it('names the preset each box of the menu is for', () => {
    const body = html(true);
    expect(body).toMatch(/<input\b[^>]*aria-label="Show in menu: Hall"[^>]*checked/);
    expect(body).toMatch(/<input\b[^>]*aria-label="Show in menu: Pit lane"/);
  });

  it('marks the preset loaded into the setup', () => {
    expect(html(true)).not.toContain('picked');
    expect(html(true, 'hall').match(/picked/g)).toHaveLength(1);
  });
});
