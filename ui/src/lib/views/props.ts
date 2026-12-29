import type { MessageKey, Params } from '../i18n';
import type { Snapshot } from '../protocol';
import type { LogEntry } from './events';
import type { GhostSetup } from './ghost';
import type { SpeedMode } from './speed';
import type { ViewReplay } from './viewApi';

/** What every race view design gets from the page around it. */
export interface ViewProps {
  snapshot: Snapshot;
  /** How the replay shown plays, for the race clock running on between
   * snapshots (runningClock.svelte.ts); `null` or missing: the race. */
  replay?: ViewReplay | null;
  /** The lanes to show, counted from 0. */
  lanes: number[];
  speed: SpeedMode;
  /** Where the track's logo is served, for designs that show the logo;
   * `null`: it has none, or the display hides it. */
  trackLogo?: string | null;
  /** Whether the display shows its logo, the track's or else the theme's
   * or SlotPilot's (RaceLogo.svelte); shown when left out. */
  showLogo?: boolean;
  /** The ghost, in the driver views during practice and qualifying;
   * `null` or missing: none. */
  ghost?: GhostSetup | null;
  t: (key: MessageKey, params?: Params) => string;
}

/** A design that also lists the race events. */
export interface LogViewProps extends ViewProps {
  /** Race events, newest first. */
  log: LogEntry[];
}
