/** A translated text; `{name}` is replaced by a parameter. Texts that
 * depend on a number have a form for one and for any other count. */
export type Message = string | { one: string; other: string };
