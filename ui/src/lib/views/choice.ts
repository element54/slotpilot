// A display's choice of kinds of race event, such as those it speaks
// (`say.ts`) or plays a tone for (`signals.ts`): kept in the view link as
// a parameter of kinds separated by commas, left out for the defaults.

/** How a choice among `all` (in list order) with `defaults` is read,
 * written and changed. */
export interface KindChoice<K extends string> {
  /** The known kinds among `values`, in list order, without duplicates. */
  from(values: readonly unknown[]): K[];
  /** The parameter of a link: kinds separated by commas, empty for none;
   * `null` (not given) means the defaults. */
  parse(text: string | null): K[];
  /** The parameter for `chosen`; `null` when it is the defaults. */
  format(chosen: readonly K[]): string | null;
  /** `chosen` with `kind` switched on or off. */
  toggle(chosen: readonly K[], kind: K): K[];
}

/** The choice among `all` whose defaults are `defaults`. */
export function kindChoice<K extends string>(
  all: readonly K[],
  defaults: readonly K[],
): KindChoice<K> {
  const from = (values: readonly unknown[]): K[] => all.filter((kind) => values.includes(kind));
  const sortedDefaults = from(defaults);
  return {
    from,
    parse(text) {
      if (text === null) return [...sortedDefaults];
      return from(text.split(',').map((part) => part.trim()));
    },
    format(chosen) {
      const sorted = from(chosen);
      const isDefault =
        sorted.length === sortedDefaults.length &&
        sorted.every((kind, index) => kind === sortedDefaults[index]);
      return isDefault ? null : sorted.join(',');
    },
    toggle(chosen, kind) {
      return chosen.includes(kind) ? chosen.filter((k) => k !== kind) : from([...chosen, kind]);
    },
  };
}
