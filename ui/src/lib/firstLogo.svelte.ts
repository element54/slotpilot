// The logo of a chain shown on a page that draws only one address, such as
// a preview of a certificate design: the first of the chain that loads
// (`firstThatLoads`, lib/printLogo.ts), tried again whenever the chain
// changes. Made while a component is set up, as it runs an effect.
import { firstThatLoads, imageLoads } from './printLogo';

export class FirstLogo {
  /** The logo that loaded; `null` while none has, or when none does. */
  shown = $state<string | null>(null);

  constructor(
    chain: () => readonly string[],
    loads: (address: string) => Promise<boolean> = imageLoads,
  ) {
    const key = $derived(chain().join('\n'));
    $effect(() => {
      const addresses = key === '' ? [] : key.split('\n');
      let current = true;
      void firstThatLoads(addresses, loads).then((first) => {
        if (current) this.shown = first;
      });
      return () => {
        current = false;
      };
    });
  }
}
