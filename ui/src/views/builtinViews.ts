// The race views built into SlotPilot as view modules (viewApi.ts): each
// design component, unchanged, behind a small adapter that mounts it with
// Svelte and hands it its props as getters over the interface it is given
// (mounting.ts). A getter reads the interface, which reads the frame's
// state, each time the component reads the prop, so the component follows
// the snapshot, the lanes, the log and the language as it did as a child of
// the frame. A view made of blocks is its layout from the directory, drawn
// by LayoutView.svelte with the interface the view is given. The phone, the
// chaos button and the bracket get their commands from what only built-in
// views are given (`BuiltinViewApi.commands`). The layout of a package is
// drawn by LayoutView.svelte too, as a grid (`viewModule`), and so is the
// layout editor's draft in its preview (`layoutDraftModule`). See
// docs/development/views.md, "Mounting" and "Entries of packages".

import { builtinLayout } from '../lib/blockLayouts/builtin';
import type { LayoutFile } from '../lib/blockLayouts/format';
import type { LayoutFiles } from '../lib/blockLayouts/hosting';
import type { PreviewMeasure } from '../lib/layoutEditor';
import type { ViewEntry } from '../lib/views/directory';
import { builtinViewId, type BuiltinViewName } from '../lib/views/viewIds';
import type { ViewHandle, ViewId } from '../lib/views/viewApi';
import type { BuiltinViewApi } from '../lib/views/viewContext.svelte';
import type { LogEntry } from '../lib/views/events';
import { getters, svelteView, type SvelteMounting } from './mounting';
import BracketScreen from './BracketScreen.svelte';
import ChaosView from './ChaosView.svelte';
import ChronoView from './ChronoView.svelte';
import CockpitView from './CockpitView.svelte';
import ColumnsView from './ColumnsView.svelte';
import LayoutView from './LayoutView.svelte';
import PhoneView from './PhoneView.svelte';
import SportView from './SportView.svelte';
import TowerView from './TowerView.svelte';
import VintageView from './VintageView.svelte';

/** A built-in view as a module: it mounts with what only built-in views
 * get besides the interface. */
export interface BuiltinViewModule {
  mount(target: HTMLElement, view: BuiltinViewApi): ViewHandle;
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
  // A view made of blocks: its layout, drawn with the view's interface.
  const madeOfBlocks = (name: BuiltinViewName) => {
    const layout = builtinLayout(name)!;
    return svelteView(
      LayoutView,
      (view) => getters({ layout: () => layout, view: () => view }),
      svelte,
    );
  };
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
    tv: madeOfBlocks('tv'),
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

/** The modules of the layouts of packages, one per entry: the same entry
 * gives the same module, so the view stays mounted; a new revision of the
 * views of packages gives new entries, and so mounts the view anew. */
const packageModules = new WeakMap<ViewEntry, BuiltinViewModule>();

/** The module of the view of `entry`: the one built in, or for a layout of
 * a package its layout drawn by `LayoutView` with the package's files;
 * `null` for none. `svelte`
 * mounts it. */
export function viewModule(entry: ViewEntry, svelte?: SvelteMounting): BuiltinViewModule | null {
  if (entry.kind === 'builtin') return builtinView(entry.id);
  const shown = entry.layoutPackage;
  if (shown === null) return null;
  let module = packageModules.get(entry);
  if (module === undefined) {
    module = svelteView(
      LayoutView,
      (view) => getters({ layout: () => shown.layout, files: () => shown.files, view: () => view }),
      svelte,
    );
    if (svelte === undefined) packageModules.set(entry, module);
  }
  return module;
}

/** What the module of the layout editor's draft reads, each time anew: the
 * draft's layout and files, and where
 * it reports what it measured. */
export interface LayoutDraftSource {
  layout: () => LayoutFile;
  files: () => LayoutFiles;
  onmeasure: (measure: PreviewMeasure) => void;
}

/** The module of the layout editor's draft in its preview (`preview=1` of
 * `LAYOUT_DRAFT_VIEW`): one `LayoutView` that follows the draft, so a
 * block moved or changed stays mounted, and that reports where it drew
 * its grid and blocks. `svelte` mounts it. */
export function layoutDraftModule(
  source: LayoutDraftSource,
  svelte?: SvelteMounting,
): BuiltinViewModule {
  return svelteView(
    LayoutView,
    (view) =>
      getters({
        layout: source.layout,
        files: source.files,
        onmeasure: () => source.onmeasure,
        view: () => view,
      }),
    svelte,
  );
}
