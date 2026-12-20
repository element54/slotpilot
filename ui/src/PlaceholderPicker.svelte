<script lang="ts">
  // A list to insert a placeholder into a text from (lib/placeholders.ts),
  // below the text's field `field` (its id): it reads `label` until one is
  // chosen, puts the placeholder in where the field's cursor was (in place
  // of the text selected; at the end while the field never had a cursor),
  // hands the new text to `oninsert`, puts the cursor back in the field
  // after the placeholder and reads `label` again. Choosing in the list
  // takes the focus from the field, so the cursor is noted as it moves.
  // The layout editor offers it below the texts of the block `text`.
  import { tick } from 'svelte';
  import type { PlaceholderChoice } from './lib/blocks/textPlaceholders';
  import { insertPlaceholder, type TextSelection } from './lib/placeholders';

  let {
    label,
    groups,
    field,
    text,
    oninsert,
  }: {
    label: string;
    /** The placeholders in groups, each with its label. */
    groups: readonly { label: string; options: readonly PlaceholderChoice[] }[];
    /** The id of the text's field. */
    field: string;
    /** The text as it is. */
    text: string;
    oninsert: (text: string) => void;
  } = $props();

  /** Where the field's cursor was last, `null` until it had one. */
  let selection: TextSelection | null = null;

  /** The text's field, if it shows. */
  function fieldElement(): HTMLInputElement | HTMLTextAreaElement | null {
    const found = document.getElementById(field);
    return found instanceof HTMLInputElement || found instanceof HTMLTextAreaElement ? found : null;
  }

  $effect(() => {
    const element = fieldElement();
    if (element === null) return;
    const note = () => {
      if (element.selectionStart !== null && element.selectionEnd !== null) {
        selection = { start: element.selectionStart, end: element.selectionEnd };
      }
    };
    const events = ['select', 'keyup', 'click', 'input', 'blur'] as const;
    for (const event of events) element.addEventListener(event, note);
    return () => {
      for (const event of events) element.removeEventListener(event, note);
    };
  });

  async function picked(event: Event & { currentTarget: HTMLSelectElement }) {
    const select = event.currentTarget;
    const placeholder = select.value;
    select.value = '';
    if (placeholder === '') return;
    const inserted = insertPlaceholder(text, placeholder, selection);
    oninsert(inserted.text);
    selection = { start: inserted.caret, end: inserted.caret };
    await tick();
    const element = fieldElement();
    element?.focus();
    element?.setSelectionRange(inserted.caret, inserted.caret);
  }
</script>

<select class="placeholder-picker" aria-label={label} onchange={picked}>
  <option value="">{label}</option>
  {#each groups as group (group.label)}
    <optgroup label={group.label}>
      {#each group.options as option (option.value)}
        <option value={option.value}>{option.label}</option>
      {/each}
    </optgroup>
  {/each}
</select>

<style>
  .placeholder-picker {
    margin-top: 0.35rem;
    max-width: 100%;
  }
</style>
