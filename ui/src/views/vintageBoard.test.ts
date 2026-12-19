import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import { snapshot } from '../lib/blocks/testing';
import { translate, type MessageKey, type Params } from '../lib/i18n';
import { sessionTitle } from '../lib/session';
import VintageBoard from './blocks/VintageBoard.svelte';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

describe('the badge of the vintage board', () => {
  it('names the session only, with no product lettering', () => {
    const shown = snapshot();
    const html = render(VintageBoard, {
      props: { snapshot: shown, lanes: [0, 1], speed: 'off', showLogo: false, t },
    }).body;
    const badge = /<div class="badge[^"]*">([\s\S]*?)<\/div>/.exec(html)?.[1] ?? '';
    expect(badge).toContain(sessionTitle(shown, t));
    expect(badge).not.toContain('brand');
    expect(html).not.toContain('SlotPilot');
  });
});
