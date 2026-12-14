<script lang="ts">
  // A choice from a known list, in place of a <select> with many entries:
  // the shared combo box in its known-values mode. Typing narrows the list
  // (any part of an entry's text, any case); an entry is picked with the
  // mouse or ArrowDown/ArrowUp and Enter. The field shows the entry's text
  // and keeps its value (an id); text that names no entry is never taken:
  // leaving the field goes back to the current choice, Escape too. An
  // entry with the value '' is the empty choice ("– none –"): its text is
  // the placeholder, and emptying the field picks it. Logic in lib/pick.ts.
  import { untrack } from 'svelte';
  import ComboBox from './ComboBox.svelte';
  import type { ComboOption } from './lib/combo';
  import type { MessageKey, Params } from './lib/i18n';
  import { pickFromText, pickOptions, pickPlaceholder, pickText } from './lib/pick';

  interface Props {
    /** The chosen entry's value ('' for none). */
    value: string;
    /** The entries offered, in order (`group` for headings). */
    entries: ComboOption[];
    /** What the field is for: its name for screen readers and the list's. */
    label: string;
    /** The input's id, for a visible `<label for>` (default: its own). */
    id?: string;
    /** Shown while nothing is chosen (default: the empty choice's text). */
    placeholder?: string;
    disabled?: boolean;
    /** An action, such as "add a driver …": picking an entry only calls
     * `onchange` and the field empties again; `value` stays ''. */
    resets?: boolean;
    /** Called with the value of an entry picked other than the chosen
     * one (with `resets`, with every entry picked). */
    onchange?: (value: string) => void;
    t: (key: MessageKey, params?: Params) => string;
  }

  let {
    value = $bindable(),
    entries,
    label,
    id,
    placeholder,
    disabled = false,
    resets = false,
    onchange,
    t,
  }: Props = $props();

  const ownId = $props.id();

  let text = $state(untrack(() => (resets ? '' : pickText(entries, value))));
  /** Whether the text was typed and not settled yet. */
  let typing = $state(false);

  // A choice or entries changed from elsewhere show, unless typing goes on.
  $effect.pre(() => {
    const shown = resets ? '' : pickText(entries, value);
    untrack(() => {
      if (!typing) text = shown;
    });
  });

  function typed(next: string) {
    text = next;
    typing = true;
  }

  function take(option: ComboOption) {
    typing = false;
    if (resets) {
      text = '';
      onchange?.(option.value);
      return;
    }
    text = pickText(entries, option.value);
    if (option.value === value) return;
    value = option.value;
    onchange?.(option.value);
  }

  function settle(how: 'leave' | 'escape') {
    if (!typing) return;
    typing = false;
    if (how === 'leave' && !resets) {
      const named = pickFromText(entries, text, value);
      const option = entries.find((entry) => entry.value === named);
      if (named !== value && option) {
        take(option);
        return;
      }
    }
    text = resets ? '' : pickText(entries, value);
  }
</script>

<ComboBox
  bind:value={() => text, typed}
  id={id ?? ownId}
  options={(query) => pickOptions(entries, query)}
  note={t('combo.no_match')}
  filters
  pick={take}
  chosen={resets ? '' : value}
  onsettle={settle}
  listLabel={label}
  buttonLabel={t('combo.show_list')}
  ariaLabel={label}
  placeholder={placeholder ?? pickPlaceholder(entries)}
  {disabled}
/>
