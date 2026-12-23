// Pick boxes (PickBox.svelte): a combo box that takes only the entries of
// its list. Typing narrows the list; the field shows an entry's text and
// keeps its value (an id); text that names no entry is never taken.

import type { ComboOption } from './combo';

/** The value of the entry that makes something new; no id. */
export const CREATE = '+';

/** The entries whose text contains `query` (any case; empty: all). */
export function pickOptions(entries: ComboOption[], query: string): ComboOption[] {
  const wanted = query.trim().toLocaleLowerCase();
  if (wanted === '') return entries;
  return entries.filter((entry) => entry.text.toLocaleLowerCase().includes(wanted));
}

/** What the field shows for `value`: the entry's text; nothing for the
 * empty choice (its text is the placeholder) or a value not offered. */
export function pickText(entries: ComboOption[], value: string): string {
  if (value === '') return '';
  return entries.find((entry) => entry.value === value)?.text ?? '';
}

/** The text shown while the field is empty: the empty choice's text. */
export function pickPlaceholder(entries: ComboOption[]): string | undefined {
  return entries.find((entry) => entry.value === '')?.text;
}

/** The value the text left in the field stands for: the entry it names in
 * full (any case, spaces around ignored), the empty choice when it is
 * empty and the list offers one, else the `current` value unchanged. */
export function pickFromText(entries: ComboOption[], text: string, current: string): string {
  const wanted = text.trim().toLocaleLowerCase();
  const usable = entries.filter((entry) => !entry.disabled);
  if (wanted === '') {
    return usable.some((entry) => entry.value === '') ? '' : current;
  }
  const named = usable.find((entry) => entry.text.trim().toLocaleLowerCase() === wanted);
  return named ? named.value : current;
}

/** Entries for things with an id and a name (drivers, teams, cars): the
 * value is the id after `prefix` (e.g. `driver:`), the text the name. */
export function idEntries(
  items: readonly { id: number; name: string }[],
  options: { prefix?: string; group?: string } = {},
): ComboOption[] {
  return items.map((item) => ({
    value: `${options.prefix ?? ''}${item.id}`,
    text: item.name,
    ...(options.group === undefined ? {} : { group: options.group }),
  }));
}
