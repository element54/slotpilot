import { render } from 'svelte/server';
import type { Component } from 'svelte';
import { describe, expect, it } from 'vitest';
import type { CertificateTexts } from '../lib/api';
import type { Certificate } from '../lib/certificates';
import { builtinFieldDesigns } from '../lib/certificateDesign/builtin';
import { fieldText, fieldTops } from '../lib/certificateDesign/render';
import { translate, type MessageKey, type Params } from '../lib/i18n';
import Kids from './Kids.svelte';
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

/** What a design is given, signed by `signature`. */
function props(signature: string): DesignProps {
  const texts: CertificateTexts = {
    date: '11 December 2026',
    event: 'Club race',
    location: 'Cellar',
    signature,
  };
  return {
    certificate,
    texts,
    subtitle: '',
    photo: null,
    carImage: null,
    logo: null,
    language: 'en',
    t,
  };
}

/** The design's page as HTML, signed by `signature`. */
function page(design: Component<DesignProps>, signature: string): string {
  return render(design, { props: props(signature) }).body;
}

describe('the built-in certificate designs', () => {
  const designs = { Kids, Motorsport, Retro };

  it('carry no product lettering', () => {
    for (const [name, design] of Object.entries(designs)) {
      for (const signature of ['', 'Race control']) {
        expect(page(design, signature), name).not.toContain('SlotPilot');
      }
    }
    for (const [name, { design }] of Object.entries(builtinFieldDesigns)) {
      for (const signature of ['', 'Race control']) {
        const texts = design.fields.map((field) => fieldText(field, props(signature)));
        expect(texts.join(' '), name).not.toContain('SlotPilot');
      }
    }
  });

  it('head the classic one with the signature text, and leave the line out without one', () => {
    const { fields } = builtinFieldDesigns.classic.design;
    const kicker = fields.findIndex(
      (field) => field.kind === 'text' && field.text === '{signature}',
    );
    expect(fieldText(fields[kicker], props('Race control'))).toBe('Race control');
    expect(fieldText(fields[kicker], props(''))).toBe('');
    // The title moves up into its place.
    const title = kicker + 1;
    const top = (signature: string) =>
      fieldTops(
        fields,
        (index) => fieldText(fields[index], props(signature)) !== '' || index !== kicker,
      )[title];
    expect(top('')).toBeLessThan(top('Race control'));
  });
});
