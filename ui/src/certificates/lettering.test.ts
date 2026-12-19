import { render } from 'svelte/server';
import type { Component } from 'svelte';
import { describe, expect, it } from 'vitest';
import type { CertificateTexts } from '../lib/api';
import type { Certificate } from '../lib/certificates';
import { translate, type MessageKey, type Params } from '../lib/i18n';
import Classic from './Classic.svelte';
import Kids from './Kids.svelte';
import Minimal from './Minimal.svelte';
import Motorsport from './Motorsport.svelte';
import Retro from './Retro.svelte';
import type { DesignProps } from './props';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

const certificate: Certificate = {
  index: 0,
  place: 1,
  name: 'Anna',
  drivers: [],
  team: false,
  car: null,
  photoDriver: null,
  photoCar: null,
  stats: [{ id: 'laps', value: '40' }],
};

/** The design's page as HTML, signed by `signature`. */
function page(design: Component<DesignProps>, signature: string): string {
  const texts: CertificateTexts = {
    date: '11 December 2026',
    event: 'Club race',
    location: 'Cellar',
    signature,
  };
  return render(design, {
    props: {
      certificate,
      texts,
      subtitle: '',
      photo: null,
      carImage: null,
      logo: null,
      language: 'en',
      t,
    },
  }).body;
}

describe('the built-in certificate designs', () => {
  const designs = { Classic, Kids, Minimal, Motorsport, Retro };

  it('carry no product lettering', () => {
    for (const [name, design] of Object.entries(designs)) {
      for (const signature of ['', 'Race control']) {
        expect(page(design, signature), name).not.toContain('SlotPilot');
      }
    }
  });

  it('head the classic one with the signature text, and leave the line out without one', () => {
    expect(page(Classic, 'Race control')).toMatch(/class="kicker[^"]*"[^>]*>\s*Race control\s*</);
    expect(page(Classic, '')).not.toContain('kicker');
  });
});
