// Suggestions for a car's maker, model and class in the roster form: the
// values the existing cars already use, so the same maker is not typed
// in three spellings. Anything else may still be typed.

/** What the suggestions are made from (a `Car` or a `CarInput`). */
export interface CarValues {
  maker: string | null;
  model: string | null;
  class: string | null;
}

const order = new Intl.Collator(undefined, { sensitivity: 'base', numeric: true });

/** The values used, trimmed, without empty ones, once per value in any
 * case (in the spelling used most often, on a tie the one seen first),
 * sorted alphabetically. */
export function distinctValues(values: (string | null | undefined)[]): string[] {
  /** Per value in lower case: how often each spelling occurs, in the
   * order first seen. */
  const spellings = new Map<string, Map<string, number>>();
  for (const value of values) {
    const text = value?.trim();
    if (!text) continue;
    const key = text.toLowerCase();
    let counts = spellings.get(key);
    if (!counts) spellings.set(key, (counts = new Map()));
    counts.set(text, (counts.get(text) ?? 0) + 1);
  }
  const chosen = [...spellings.values()].map((counts) => {
    let best = '';
    let most = 0;
    for (const [text, count] of counts) {
      if (count > most) [best, most] = [text, count];
    }
    return best;
  });
  return chosen.sort(order.compare);
}

/** The values holding what was typed, in any case; all of them while
 * nothing is typed. */
export function matchingValues(values: string[], typed: string): string[] {
  const query = typed.trim().toLowerCase();
  if (query === '') return values;
  return values.filter((value) => value.toLowerCase().includes(query));
}

/** The makers the cars use. */
export function carMakers(cars: CarValues[]): string[] {
  return distinctValues(cars.map((car) => car.maker));
}

/** The classes the cars use. */
export function carClasses(cars: CarValues[]): string[] {
  return distinctValues(cars.map((car) => car.class));
}

/** The models the cars of `maker` use (in any case); every model while
 * no maker is given. */
export function carModels(cars: CarValues[], maker: string | null): string[] {
  const wanted = maker?.trim().toLowerCase() ?? '';
  const of =
    wanted === '' ? cars : cars.filter((car) => car.maker?.trim().toLowerCase() === wanted);
  return distinctValues(of.map((car) => car.model));
}
