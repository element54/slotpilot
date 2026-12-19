import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import DescribedForm from './DescribedForm.svelte';
import type { FormDescription } from './lib/form/described';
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
});
