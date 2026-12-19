// How a design component becomes a module of a view or a block: mounted
// with Svelte and handed its props as getters over the interface it is
// given, so that it follows the snapshot, the lanes, the log and the
// language as it did as a child of the frame. The views built in
// (builtinViews.ts) and the blocks built in (builtinBlocks.ts) are made
// with it. See docs/development/views.md, "Mounting".

import { mount, unmount, type Component } from 'svelte';
import type { ViewModuleOf } from '../lib/views/host';
import type { BuiltinBlockApi, BuiltinViewApi } from '../lib/views/viewContext.svelte';

/** How a component is mounted and unmounted: Svelte's own, or a test's. */
export interface SvelteMounting {
  mount: typeof mount;
  unmount: typeof unmount;
}

/** An object whose every property is a getter calling its function in
 * `read`, so that a component reads the value anew at each access. */
export function getters<P extends object>(read: { [K in keyof P]: () => P[K] }): P {
  const props = {} as P;
  for (const key of Object.keys(read) as (keyof P & string)[]) {
    Object.defineProperty(props, key, { get: read[key], enumerable: true });
  }
  return props;
}

/** A design component as a view module, or as a block's module with the
 * interface of a block (`V`): mounted in the target with the props `props`
 * makes from the interface (getters, see `getters`), and unmounted again
 * with Svelte. */
export function svelteView<
  P extends Record<string, any>,
  V extends BuiltinViewApi | BuiltinBlockApi = BuiltinViewApi,
>(
  component: Component<P>,
  props: (view: V) => P,
  svelte: SvelteMounting = { mount, unmount },
): ViewModuleOf<V> {
  return {
    mount(target, view) {
      const shown = svelte.mount(component, { target, props: props(view) });
      return {
        unmount() {
          void svelte.unmount(shown);
        },
      };
    },
  };
}
