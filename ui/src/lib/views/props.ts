import type { MessageKey, Params } from '../i18n';
import type { Snapshot } from '../protocol';
import type { LogEntry } from './events';
import type { SpeedMode } from './speed';

/** What every race view design gets from the page around it. */
export interface ViewProps {
  snapshot: Snapshot;
  /** The lanes to show, counted from 0. */
  lanes: number[];
  speed: SpeedMode;
  t: (key: MessageKey, params?: Params) => string;
}

/** A design that also lists the race events. */
export interface LogViewProps extends ViewProps {
  /** Race events, newest first. */
  log: LogEntry[];
}
