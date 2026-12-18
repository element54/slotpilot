// The icons of the race control app (Lucide, ISC; shipped in the bundle,
// no font and no network). Each page, race view and race command has one,
// so the menu and the buttons look the same wherever they appear. The
// icons only go with a text or an accessible label, never instead of it.

import Siren from '@lucide/svelte/icons/siren';
import MoonStar from '@lucide/svelte/icons/moon-star';
import type { LucideIcon } from '@lucide/svelte';
import AppWindow from '@lucide/svelte/icons/app-window';
import Sigma from '@lucide/svelte/icons/sigma';
import Network from '@lucide/svelte/icons/network';
import Cable from '@lucide/svelte/icons/cable';
import CircuitBoard from '@lucide/svelte/icons/circuit-board';
import Car from '@lucide/svelte/icons/car';
import ChartColumn from '@lucide/svelte/icons/chart-column';
import ChartLine from '@lucide/svelte/icons/chart-line';
import ChevronsRight from '@lucide/svelte/icons/chevrons-right';
import CircleGauge from '@lucide/svelte/icons/circle-gauge';
import Clock3 from '@lucide/svelte/icons/clock-3';
import ClipboardList from '@lucide/svelte/icons/clipboard-list';
import Columns3 from '@lucide/svelte/icons/columns-3';
import DatabaseBackup from '@lucide/svelte/icons/database-backup';
import ServerCog from '@lucide/svelte/icons/server-cog';
import Flag from '@lucide/svelte/icons/flag';
import Gauge from '@lucide/svelte/icons/gauge';
import Info from '@lucide/svelte/icons/info';
import Key from '@lucide/svelte/icons/key';
import KeyRound from '@lucide/svelte/icons/key-round';
import LayoutGrid from '@lucide/svelte/icons/layout-grid';
import ListOrdered from '@lucide/svelte/icons/list-ordered';
import Milestone from '@lucide/svelte/icons/milestone';
import LogIn from '@lucide/svelte/icons/log-in';
import Pause from '@lucide/svelte/icons/pause';
import Play from '@lucide/svelte/icons/play';
import Medal from '@lucide/svelte/icons/medal';
import Plug from '@lucide/svelte/icons/plug';
import RefreshCw from '@lucide/svelte/icons/refresh-cw';
import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
import Route from '@lucide/svelte/icons/route';
import ScrollText from '@lucide/svelte/icons/scroll-text';
import Presentation from '@lucide/svelte/icons/presentation';
import Puzzle from '@lucide/svelte/icons/puzzle';
import QrCode from '@lucide/svelte/icons/qr-code';
import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
import Smartphone from '@lucide/svelte/icons/smartphone';
import Square from '@lucide/svelte/icons/square';
import SteeringWheel from '@lucide/svelte/icons/steering-wheel';
import Timer from '@lucide/svelte/icons/timer';
import Trash from '@lucide/svelte/icons/trash';
import Trophy from '@lucide/svelte/icons/trophy';
import Tv from '@lucide/svelte/icons/tv';
import Undo2 from '@lucide/svelte/icons/undo-2';
import UserRound from '@lucide/svelte/icons/user-round';
import Users from '@lucide/svelte/icons/users';
import UsersRound from '@lucide/svelte/icons/users-round';
import Volume2 from '@lucide/svelte/icons/volume-2';
import X from '@lucide/svelte/icons/x';
import type { Page } from './menu';
import type { RaceCommand, RaceStatus } from './protocol';
import type { Design } from './views/route';

export type { LucideIcon };

/** The icon of each page in the menu. */
export const pageIcons: Record<Page, LucideIcon> = {
  race: Flag,
  results: Trophy,
  records: Medal,
  statistics: ChartColumn,
  series: Milestone,
  evenings: MoonStar,
  log: ScrollText,
  analysis: ChartLine,
  drivers: SteeringWheel,
  teams: UsersRound,
  cars: Car,
  signups: QrCode,
  race_profiles: SlidersHorizontal,
  slideshow: Presentation,
  command_log: ClipboardList,
  track_profiles: Route,
  osrp_devices: CircuitBoard,
  users: Users,
  api_tokens: Key,
  extensions: Puzzle,
  track_test: Cable,
  connector_test: Plug,
  backup: DatabaseBackup,
  service: ServerCog,
  login_settings: KeyRound,
  browser_settings: AppWindow,
  network_settings: Network,
  speech_settings: Volume2,
  result_settings: Sigma,
  view_chooser: LayoutGrid,
  about: Info,
  account: UserRound,
  login: LogIn,
};

/** The icon of each race view design in the menu. */
export const designIcons: Record<Design, LucideIcon> = {
  tv: Tv,
  tower: ListOrdered,
  cockpit: Gauge,
  columns: Columns3,
  phone: Smartphone,
  sport: CircleGauge,
  chrono: Timer,
  vintage: Clock3,
  bracket: Network,
  chaos: Siren,
};

/** The icon of a race command's button, as `commandLabel` names it: the
 * next run or heat goes on rather than plays, and a pause while the start
 * lights count down calls the start off. */
export function commandIcon(
  command: RaceCommand,
  state: RaceStatus,
  countingDown = false,
): LucideIcon {
  switch (command) {
    case 'start':
      return state === 'between_runs' ? ChevronsRight : Play;
    case 'resume':
      return Play;
    case 'pause':
      return countingDown ? X : Pause;
    case 'end_run':
      return Square;
    case 'end':
      return Flag;
    case 'discard_heat':
      return RefreshCw;
    case 'back_to_setup':
      return Undo2;
    case 'restart':
      return RotateCcw;
    case 'discard':
      return Trash;
  }
}
