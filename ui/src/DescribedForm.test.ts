import { createRawSnippet } from 'svelte';
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import DescribedForm from './DescribedForm.svelte';
import type { DescribedField, FormDescription } from './lib/form/described';
import { translate, type MessageKey } from './lib/i18n';

const t = (key: MessageKey) => translate('en', key);

/** The form as HTML for `description` with `values`. */
function html(description: FormDescription, values: Record<string, unknown>): string {
  return render(DescribedForm, {
    props: { t, language: 'en', description, values: values as never },
  }).body;
}

describe('DescribedForm', () => {
  const weather: FormDescription = [
    { type: 'switch', key: 'weather', label: 'Weather', help: 'Shown in the header' },
  ];

  it('shows a switch as a checkbox that reads as one, its label beside it', () => {
    const body = html(weather, { weather: true });
    const input = /<input[^>]*type="checkbox"[^>]*>/.exec(body)?.[0] ?? '';
    expect(input).toMatch(/role="switch"/);
    expect(input).toMatch(/\bchecked\b/);
    expect(input).toMatch(/aria-describedby="[^"]*-weather-help"/);
    expect(body).toMatch(
      /<label class="check[^"]*"[^>]*>[\s\S]*<input[\s\S]*Weather[\s\S]*<\/label>/,
    );
    expect(body).toContain('Shown in the header');
  });

  it('shows a switch that is off unchecked', () => {
    const input = /<input[^>]*type="checkbox"[^>]*>/.exec(html(weather, { weather: false }))?.[0];
    expect(input).toBeDefined();
    expect(input).not.toMatch(/\bchecked\b/);
  });

  it('gives the extra below a field the id of its control', () => {
    const extra = createRawSnippet((field: () => DescribedField, id: () => string) => ({
      render: () => `<span class="extra" data-key="${field().key}" data-for="${id()}"></span>`,
    }));
    const body = render(DescribedForm, {
      props: {
        t,
        language: 'en',
        description: [{ type: 'text', key: 'text', label: 'Text' }],
        values: { text: 'Lap' },
        extra,
      },
    }).body;
    const id = /<input[^>]*\bid="([^"]+)"/.exec(body)?.[1];
    expect(id).toMatch(/-text$/);
    expect(body).toContain(`<span class="extra" data-key="text" data-for="${id}"></span>`);
  });
});
