// The race views built into SlotPilot as view modules (viewApi.ts): each
// design component, unchanged, behind a small adapter that mounts it with
// Svelte and hands it its props as getters over the interface it is given.
// A getter reads the interface, which reads the frame's state, each time
// the component reads the prop, so the component follows the snapshot, the
// lanes, the log and the language as it did as a child of the frame. The
// phone, the chaos button and the bracket get their commands from what only
// built-in views are given (`BuiltinViewApi.commands`). See
// docs/development/views.md, "Mounting".

import { mount, unmount, type Component } from 'svelte';
import { builtinViewId, type BuiltinViewName } from '../lib/views/viewIds';
import type { ViewHandle, ViewId } from '../lib/views/viewApi';
import type { ViewModuleOf } from '../lib/views/host';
import type { BuiltinBlockApi, BuiltinViewApi } from '../lib/views/viewContext.svelte';
import type { LogEntry } from '../lib/views/events';
import BracketScreen from './BracketScreen.svelte';
import ChaosView from './ChaosView.svelte';
import ChronoView from './ChronoView.svelte';
import CockpitView from './CockpitView.svelte';
import ColumnsView from './ColumnsView.svelte';
import PhoneView from './PhoneView.svelte';
import SportView from './SportView.svelte';
import TowerView from './TowerView.svelte';
import TvView from './TvView.svelte';
import VintageView from './VintageView.svelte';

/** A built-in view as a module: it mounts with what only built-in views
 * get besides the interface. */
export interface BuiltinViewModule {
  mount(target: HTMLElement, view: BuiltinViewApi): ViewHandle;
}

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

/** What every design with lanes reads. */
const withLanes = (view: BuiltinViewApi) => ({
  snapshot: () => view.snapshot,
  // The interface's lanes and log as they are, without a copy.
  lanes: () => view.lanes.shown as number[],
  speed: () => view.speed,
  t: () => view.t,
});

/** The built-in views mounted through the interface, by id; `svelte`
 * mounts them. */
export function builtinModules(svelte?: SvelteMounting): ReadonlyMap<ViewId, BuiltinViewModule> {
  const withTrackLogo = (view: BuiltinViewApi) => ({
    ...withLanes(view),
    trackLogo: () => view.look.trackLogo,
  });
  const withLog = (view: BuiltinViewApi) => ({
    ...withTrackLogo(view),
    log: () => view.log as LogEntry[],
  });
  const withGhost = (view: BuiltinViewApi) => ({
    ...withLanes(view),
    ghost: () => view.ghost,
  });
  const byName = {
    tv: svelteView(TvView, (view) => getters(withLog(view)), svelte),
    tower: svelteView(TowerView, (view) => getters(withLog(view)), svelte),
    cockpit: svelteView(CockpitView, (view) => getters(withGhost(view)), svelte),
    columns: svelteView(ColumnsView, (view) => getters(withGhost(view)), svelte),
    sport: svelteView(SportView, (view) => getters(withTrackLogo(view)), svelte),
    chrono: svelteView(ChronoView, (view) => getters(withTrackLogo(view)), svelte),
    vintage: svelteView(VintageView, (view) => getters(withTrackLogo(view)), svelte),
    // Chaos for everyone, pause and resume for race control, and the
    // frame's lane choice where the driver may choose.
    phone: svelteView(
      PhoneView,
      (view) =>
        getters({
          ...withGhost(view),
          buttons: () => view.commands.buttons,
          toggleHeld: () => view.commands.toggleHeld,
          error: () => view.commands.error,
          onchaos: () => view.commands.chaos,
          ontoggle: () => view.commands.toggle,
          onchangelanes: () => (view.lanes.canChoose ? view.lanes.choose : null),
        }),
      svelte,
    ),
    // Race control's buttons take the button's place while they show.
    chaos: svelteView(
      ChaosView,
      (view) =>
        getters({
          snapshot: () => view.snapshot,
          t: () => view.t,
          replay: () => view.source !== 'live',
          onchaos: () => view.commands.chaos,
          commands: () => view.commands.raceControl ?? undefined,
          recovery: () => view.commands.recovery,
          lost: () => view.commands.lost,
        }),
      svelte,
    ),
    // The bracket in its own look, race control's buttons at its bottom.
    bracket: svelteView(
      BracketScreen,
      (view) =>
        getters({
          snapshot: () => view.snapshot,
          vintage: () => false,
          trackLogo: () => view.look.trackLogo,
          footer: () => view.commands.raceControl ?? undefined,
          t: () => view.t,
        }),
      svelte,
    ),
  } satisfies Record<BuiltinViewName, BuiltinViewModule>;
  return new Map(
    Object.entries(byName).map(([name, module]) => [
      builtinViewId(name as BuiltinViewName),
      module,
    ]),
  );
}

const modules = builtinModules();

/** The module of built-in view `id`; `null` for none. */
export function builtinView(id: ViewId): BuiltinViewModule | null {
  return modules.get(id) ?? null;
}
