// The blocks built into SlotPilot as block modules (blockApi.ts): each
// component behind a small adapter, as the views built in are
// (builtinViews.ts, both with mounting.ts), mounted with Svelte and handed
// its props as getters over the block's interface, so it follows the
// snapshot, the lanes, the log and the language as a view's child does.
// Their entries, with names, sizes and settings, are in
// lib/views/blockEntries.ts; a test holds the two to the same types. The
// chaos button and the phone are the views of those names, filling their
// field (`block`), with the commands their entries give
// (`BuiltinBlockApi.commands`, `blockCommands`). See
// docs/development/views.md, "Drawing a layout".

import type { LogEntry } from '../lib/views/events';
import type { BlockModuleOf } from '../lib/blockLayouts/hosting';
import type { BlockType } from '../lib/views/blockApi';
import type { BuiltinBlockApi } from '../lib/views/viewContext.svelte';
import { Api, type SeriesDetail } from '../lib/api';
import { laneCardParts } from '../lib/blocks/laneCards';
import { readSignup as readSignupOf, type SignupReader } from '../lib/blocks/signupQr';
import { readOnce } from '../lib/blocks/settings';
import type { ViewAnnouncement } from '../lib/views/viewApi';
import { getters, svelteView, type SvelteMounting } from './mounting';
import BestLapsBlock from './blocks/BestLapsBlock.svelte';
import BestNoticeBlock from './blocks/BestNoticeBlock.svelte';
import BoardsFooter from './blocks/BoardsFooter.svelte';
import BoardsHeader from './blocks/BoardsHeader.svelte';
import BracketBlock from './blocks/BracketBlock.svelte';
import ChronoHeader from './blocks/ChronoHeader.svelte';
import ChronoWatches from './blocks/ChronoWatches.svelte';
import ClockBlock from './blocks/ClockBlock.svelte';
import CockpitCards from './blocks/CockpitCards.svelte';
import CockpitColumns from './blocks/CockpitColumns.svelte';
import EveningBlock from './blocks/EveningBlock.svelte';
import FuelBlock from './blocks/FuelBlock.svelte';
import GhostBlock from './blocks/GhostBlock.svelte';
import HeatPlanBlock from './blocks/HeatPlanBlock.svelte';
import ImageBlock from './blocks/ImageBlock.svelte';
import LaneBoards from './blocks/LaneBoards.svelte';
import LaneCards from './blocks/LaneCards.svelte';
import LapChartBlock from './blocks/LapChartBlock.svelte';
import LapsBlock from './blocks/LapsBlock.svelte';
import LastLapsBlock from './blocks/LastLapsBlock.svelte';
import LogoBlock from './blocks/LogoBlock.svelte';
import SectorsBlock from './blocks/SectorsBlock.svelte';
import SeriesBlock from './blocks/SeriesBlock.svelte';
import SignupQrBlock from './blocks/SignupQrBlock.svelte';
import SportDials from './blocks/SportDials.svelte';
import SportHeader from './blocks/SportHeader.svelte';
import StandingsBlock from './blocks/StandingsBlock.svelte';
import StartLightsBlock from './blocks/StartLightsBlock.svelte';
import StatusBlock from './blocks/StatusBlock.svelte';
import TextBlock from './blocks/TextBlock.svelte';
import TickerBlock from './blocks/TickerBlock.svelte';
import TimeOfDayBlock from './blocks/TimeOfDayBlock.svelte';
import TiresBlock from './blocks/TiresBlock.svelte';
import TvFooter from './blocks/TvFooter.svelte';
import TvHeader from './blocks/TvHeader.svelte';
import VintageBoard from './blocks/VintageBoard.svelte';
import VintageClock from './blocks/VintageClock.svelte';
import TowerList from './blocks/TowerList.svelte';
import TowerSide from './blocks/TowerSide.svelte';
import TrackPower from './blocks/TrackPower.svelte';
import RaceControlBlock from './blocks/RaceControlBlock.svelte';
import ChaosView from './ChaosView.svelte';
import PhoneView from './PhoneView.svelte';

/** How the block `series` reads a series: from the service, without a
 * login. */
export type SeriesReader = (id: number) => Promise<SeriesDetail>;

export type { SignupReader };

/** How the block `text` reads the name race control gave the run under
 * way: from the service, without a login; `null` for none or no run. */
export type RunNameReader = () => Promise<string | null>;

const api = new Api();
const readSeries: SeriesReader = (id) => api.series(id);
const readSignup: SignupReader = () => readSignupOf(api, window.location);
const readRunName: RunNameReader = () =>
  api.run().then(
    (run) => run.name,
    () => null,
  );

/** The blocks built in, by type; `svelte` mounts them, `series` reads a
 * series for the block `series`, `signup` the sign-up for `signup-qr`,
 * `runName` the name of the run for `text`. */
export function builtinBlocks(
  svelte?: SvelteMounting,
  series: SeriesReader = readSeries,
  signup: SignupReader = readSignup,
  runName: RunNameReader = readRunName,
): ReadonlyMap<BlockType, BlockModuleOf> {
  /** The snapshot, the lanes shown, the block's own settings and `t`: what
   * most blocks of a list read. */
  const listed = (block: BuiltinBlockApi) => ({
    snapshot: () => block.snapshot,
    lanes: () => block.lanes.shown as number[],
    options: () => block.options,
    t: () => block.t,
  });
  /** The snapshot, the block's own settings and `t`. */
  const plain = (block: BuiltinBlockApi) => ({
    snapshot: () => block.snapshot,
    options: () => block.options,
    t: () => block.t,
  });
  const byType: Record<BlockType, BlockModuleOf> = {
    // The three parts of the TV big screen, with the props they have as
    // the view's children.
    header: svelteView(
      TvHeader,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          replay: () => block.replay,
          trackLogo: () => block.look.trackLogo,
          showLogo: () => block.look.shownLogo !== null,
          options: () => block.options,
          t: () => block.t,
        }),
      svelte,
    ),
    'lane-cards': svelteView(
      LaneCards,
      (block: BuiltinBlockApi) => {
        // Read once per card: worked out only when the settings change.
        const parts = readOnce(laneCardParts);
        return getters({
          snapshot: () => block.snapshot,
          // The interface's lanes as they are, without a copy.
          lanes: () => block.lanes.shown as number[],
          speed: () => block.speed,
          t: () => block.t,
          // Its settings: the parts of a card, all of them by default.
          parts: () => parts(block.options),
        });
      },
      svelte,
    ),
    footer: svelteView(
      TvFooter,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          log: () => block.log as LogEntry[],
          options: () => block.options,
          t: () => block.t,
        }),
      svelte,
    ),
    // The two parts of the timing tower, with the props they had as the
    // view's children; the board works out its columns for its area.
    'tower-list': svelteView(
      TowerList,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          lanes: () => block.lanes.shown as number[],
          speed: () => block.speed,
          trackLogo: () => block.look.trackLogo,
          showLogo: () => block.look.shownLogo !== null,
          area: () => block.area,
          t: () => block.t,
        }),
      svelte,
    ),
    'tower-side': svelteView(
      TowerSide,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          replay: () => block.replay,
          log: () => block.log as LogEntry[],
          t: () => block.t,
        }),
      svelte,
    ),
    // The one part of the driver cockpit, with the props it had as the
    // view: its cards with the display's ghost.
    'cockpit-cards': svelteView(
      CockpitCards,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          lanes: () => block.lanes.shown as number[],
          speed: () => block.speed,
          ghost: () => block.ghost,
          t: () => block.t,
        }),
      svelte,
    ),
    // The two parts of the cockpit in columns, with the props they had as
    // the view's children: its columns with the display's ghost, and the
    // bar of the track power across them.
    'cockpit-columns': svelteView(
      CockpitColumns,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          lanes: () => block.lanes.shown as number[],
          speed: () => block.speed,
          ghost: () => block.ghost,
          t: () => block.t,
        }),
      svelte,
    ),
    'track-power': svelteView(
      TrackPower,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          t: () => block.t,
        }),
      svelte,
    ),
    // The two parts of the sports gauges, with the props they had as the
    // view's children: their head with the logo, and the dials.
    'sport-header': svelteView(
      SportHeader,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          replay: () => block.replay,
          trackLogo: () => block.look.trackLogo,
          showLogo: () => block.look.shownLogo !== null,
          t: () => block.t,
        }),
      svelte,
    ),
    'sport-dials': svelteView(
      SportDials,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          lanes: () => block.lanes.shown as number[],
          speed: () => block.speed,
          t: () => block.t,
        }),
      svelte,
    ),
    // The two parts of the chronograph, with the props they had as the
    // view's children: its head with the logo, and the watches.
    'chrono-header': svelteView(
      ChronoHeader,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          trackLogo: () => block.look.trackLogo,
          showLogo: () => block.look.shownLogo !== null,
          t: () => block.t,
        }),
      svelte,
    ),
    'chrono-watches': svelteView(
      ChronoWatches,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          lanes: () => block.lanes.shown as number[],
          speed: () => block.speed,
          t: () => block.t,
        }),
      svelte,
    ),
    // The two parts of the vintage board, with the props they had as the
    // view's children: the board with the logo, and its race clock.
    'vintage-board': svelteView(
      VintageBoard,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          lanes: () => block.lanes.shown as number[],
          speed: () => block.speed,
          trackLogo: () => block.look.trackLogo,
          showLogo: () => block.look.shownLogo !== null,
          t: () => block.t,
        }),
      svelte,
    ),
    'vintage-clock': svelteView(
      VintageClock,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          replay: () => block.replay,
          t: () => block.t,
        }),
      svelte,
    ),
    // The three parts of the lane boards: their head with the logo, the
    // boards with the display's ghost, and their foot with the race events.
    'boards-header': svelteView(
      BoardsHeader,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          trackLogo: () => block.look.trackLogo,
          showLogo: () => block.look.shownLogo !== null,
          t: () => block.t,
        }),
      svelte,
    ),
    'lane-boards': svelteView(
      LaneBoards,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          lanes: () => block.lanes.shown as number[],
          speed: () => block.speed,
          ghost: () => block.ghost,
          t: () => block.t,
        }),
      svelte,
    ),
    'boards-footer': svelteView(
      BoardsFooter,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          replay: () => block.replay,
          log: () => block.log as LogEntry[],
          t: () => block.t,
        }),
      svelte,
    ),
    // The blocks of the race, each with its own settings as the block's
    // interface gives them.
    clock: svelteView(
      ClockBlock,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          replay: () => block.replay,
          options: () => block.options,
          t: () => block.t,
        }),
      svelte,
    ),
    laps: svelteView(
      LapsBlock,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          options: () => block.options,
          t: () => block.t,
        }),
      svelte,
    ),
    standings: svelteView(
      StandingsBlock,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          lanes: () => block.lanes.shown as number[],
          options: () => block.options,
          area: () => block.area,
          unit: () => block.unit,
          t: () => block.t,
        }),
      svelte,
    ),
    'start-lights': svelteView(
      StartLightsBlock,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          lanes: () => block.lanes.shown as number[],
          options: () => block.options,
          t: () => block.t,
        }),
      svelte,
    ),
    status: svelteView(
      StatusBlock,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          t: () => block.t,
        }),
      svelte,
    ),
    logo: svelteView(
      LogoBlock,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          trackLogo: () => block.look.trackLogo,
          showLogo: () => block.look.shownLogo !== null,
          image: () => block.image,
          options: () => block.options,
        }),
      svelte,
    ),
    // The blocks of times and analysis.
    'last-laps': svelteView(
      LastLapsBlock,
      (block: BuiltinBlockApi) =>
        getters({ ...listed(block), area: () => block.area, unit: () => block.unit }),
      svelte,
    ),
    'best-laps': svelteView(
      BestLapsBlock,
      (block: BuiltinBlockApi) =>
        getters({ ...listed(block), area: () => block.area, unit: () => block.unit }),
      svelte,
    ),
    'lap-chart': svelteView(
      LapChartBlock,
      (block: BuiltinBlockApi) => getters(listed(block)),
      svelte,
    ),
    sectors: svelteView(SectorsBlock, (block: BuiltinBlockApi) => getters(listed(block)), svelte),
    ghost: svelteView(
      GhostBlock,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          lanes: () => block.lanes.shown as number[],
          ghost: () => block.ghost,
          t: () => block.t,
        }),
      svelte,
    ),
    'best-notice': svelteView(
      BestNoticeBlock,
      (block: BuiltinBlockApi) =>
        getters({
          ...plain(block),
          // The race events the view hears, as they come.
          heard: () => (listener: (announcement: ViewAnnouncement) => void) =>
            block.onAnnouncement(listener),
        }),
      svelte,
    ),
    // The extras of the kinds of race.
    fuel: svelteView(
      FuelBlock,
      (block: BuiltinBlockApi) =>
        getters({ ...listed(block), area: () => block.area, unit: () => block.unit }),
      svelte,
    ),
    tires: svelteView(
      TiresBlock,
      (block: BuiltinBlockApi) =>
        getters({ ...listed(block), area: () => block.area, unit: () => block.unit }),
      svelte,
    ),
    'heat-plan': svelteView(
      HeatPlanBlock,
      (block: BuiltinBlockApi) => getters(plain(block)),
      svelte,
    ),
    bracket: svelteView(
      BracketBlock,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          t: () => block.t,
        }),
      svelte,
    ),
    evening: svelteView(EveningBlock, (block: BuiltinBlockApi) => getters(plain(block)), svelte),
    series: svelteView(
      SeriesBlock,
      (block: BuiltinBlockApi) => getters({ ...listed(block), load: () => series }),
      svelte,
    ),
    // The blocks of design.
    text: svelteView(
      TextBlock,
      (block: BuiltinBlockApi) =>
        getters({
          ...plain(block),
          replay: () => block.replay,
          language: () => block.look.language,
          source: () => block.source,
          preview: () => block.preview,
          load: () => runName,
        }),
      svelte,
    ),
    image: svelteView(
      ImageBlock,
      (block: BuiltinBlockApi) =>
        getters({ image: () => block.image, options: () => block.options }),
      svelte,
    ),
    'time-of-day': svelteView(
      TimeOfDayBlock,
      (block: BuiltinBlockApi) =>
        getters({ options: () => block.options, language: () => block.look.language }),
      svelte,
    ),
    'signup-qr': svelteView(
      SignupQrBlock,
      (block: BuiltinBlockApi) =>
        getters({
          status: () => block.status,
          preview: () => block.preview,
          options: () => block.options,
          load: () => signup,
          t: () => block.t,
        }),
      svelte,
    ),
    ticker: svelteView(
      TickerBlock,
      (block: BuiltinBlockApi) =>
        getters({
          log: () => block.log,
          options: () => block.options,
          unit: () => block.unit,
          t: () => block.t,
        }),
      svelte,
    ),
    // The blocks of commands: what they give, as the login allows.
    'chaos-button': svelteView(
      ChaosView,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          t: () => block.t,
          replay: () => block.source !== 'live',
          onchaos: () => block.commands.chaos,
          // Race control's buttons in its place, where the layout has them
          // there.
          commands: () => block.commands.raceControl ?? undefined,
          recovery: () => block.commands.recovery,
          lost: () => block.commands.lost,
          block: () => true,
        }),
      svelte,
    ),
    'race-control': svelteView(
      RaceControlBlock,
      (block: BuiltinBlockApi) => getters({ commands: () => block.commands.raceControl }),
      svelte,
    ),
    phone: svelteView(
      PhoneView,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          replay: () => block.replay,
          lanes: () => block.lanes.shown as number[],
          speed: () => block.speed,
          t: () => block.t,
          ghost: () => block.ghost,
          trackLogo: () => block.look.trackLogo,
          showLogo: () => block.look.shownLogo !== null,
          buttons: () => block.commands.buttons,
          toggleHeld: () => block.commands.toggleHeld,
          error: () => block.commands.error,
          onchaos: () => block.commands.chaos,
          ontoggle: () => block.commands.toggle,
          // The frame's lane choice, where the layout lets the driver pick.
          onchangelanes: () => (block.lanes.canChoose ? block.lanes.choose : null),
          block: () => true,
        }),
      svelte,
    ),
  };
  return new Map(Object.entries(byType));
}

const blocks = builtinBlocks();

/** The module of the block built in of `type`; `null` for none. */
export function builtinBlock(type: BlockType): BlockModuleOf | null {
  return blocks.get(type) ?? null;
}
