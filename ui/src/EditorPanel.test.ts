import { render } from 'svelte/server';
import { createRawSnippet } from 'svelte';
import { describe, expect, it } from 'vitest';
import EditorPanel from './EditorPanel.svelte';
import { EditorForm } from './lib/editorForm.svelte';
import { translate, type MessageKey } from './lib/i18n';

const t = (key: MessageKey) => translate('en', key);

const children = createRawSnippet(() => ({
  render: () => `<label>Name <input name="name"></label>`,
}));

/** The frame of a form as HTML, its form being saved or not. */
function html(saving: boolean): string {
  const form = new EditorForm(() => null);
  form.saving = saving;
  return render(EditorPanel, {
    props: { t, title: 'Driver', onback: () => {}, onsave: () => true, form, children },
  }).body;
}

describe('the editor frame', () => {
  it('takes no input while the form is being saved', () => {
    // What is typed meanwhile would count as saved, and go.
    expect(html(true)).toMatch(
      /<fieldset class="contents"[^>]* disabled[^>]*>[^]*<input name="name">/,
    );
    expect(html(true)).toMatch(/<fieldset[^>]* inert/);
  });

  it('takes input otherwise', () => {
    expect(html(false)).not.toMatch(/disabled|inert/);
  });
});
