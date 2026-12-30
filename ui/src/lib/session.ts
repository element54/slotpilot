// Texts about the running session, shared by race control and the views.

import { formatLapTime } from './format';
import type { Translate } from './i18n';
import { entrantName, heatLabel, heatsOf } from './meeting';
import type { Gap, Mode, Snapshot } from './protocol';

const minutes = (ms: number) => Math.round(ms / 60_000);

function modeLabel(mode: Mode, t: Translate): string {
  return mode.kind === 'laps'
    ? t('mode.laps', { count: mode.laps })
    : t('mode.time', { minutes: minutes(mode.duration_ms) });
}

/** Whether `length` is that of a replay whose result does not say how long
 * the run was, as those of a data import. */
const notKnown = (length: Mode) => length.kind === 'laps' && length.laps === 0;

/** What runs: the kind with its length, from the race profile; only the
 * kind if the length is not known. */
export function sessionLabel(current: Snapshot, t: Translate): string {
  const { kind } = current;
  if (kind !== 'practice' && !current.knockout) {
    if (notKnown(kind === 'qualifying' ? current.qualifying.length : current.mode)) {
      return t(`kind.${kind}`);
    }
  }
  switch (current.kind) {
    case 'race':
      if (current.knockout) {
        const every = current.knockout.every;
        return every.kind === 'laps'
          ? t('mode.knockout_laps', { count: every.laps })
          : t('mode.knockout_time', { minutes: minutes(every.duration_ms) });
      }
      return modeLabel(current.mode, t);
    case 'mini':
      return current.mode.kind === 'laps'
        ? t('mini.laps', { count: current.mode.laps })
        : t('mini.time', { minutes: minutes(current.mode.duration_ms) });
    case 'practice':
      return current.practice.time_limit_ms === null
        ? t('practice.open')
        : t('practice.limit', { minutes: minutes(current.practice.time_limit_ms) });
    case 'qualifying': {
      const { length, lane: on } = current.qualifying;
      const label =
        length.kind === 'laps'
          ? t('qualifying.laps', { count: length.laps })
          : t('qualifying.time', { minutes: minutes(length.duration_ms) });
      return on === null ? label : `${label} · ${t('qualifying.one_at_a_time', { lane: on + 1 })}`;
    }
  }
}

/** Who drives in the current qualifying run, or in the next one; `name`
 * gives the name of a standings row. */
export function qualifyingNow(
  { qualifying }: Pick<Snapshot, 'qualifying'>,
  name: (row: number) => string,
): string[] {
  const { plan, run } = qualifying;
  if (!plan) return run.map(name);
  // The lanes may still show the run before.
  const seats = plan.runs[plan.current_run ?? 0]?.seats ?? [];
  return seats.flatMap((seat) =>
    plan.entrants.filter((entrant) => entrant.driver.id === seat.driver).map(entrantName),
  );
}

/** The title of a race view: what runs, and in a race in heats or a
 * qualifying by turns the heat, group or driver on show; with the driver's
 * name the lane is left out, for a shorter title. */
export function sessionTitle(current: Snapshot, t: Translate): string {
  const turn = heatLabel(heatsOf(current), current.state, t);
  const { qualifying } = current;
  const brief =
    turn !== null && qualifying.plan
      ? { ...current, qualifying: { ...qualifying, lane: null } }
      : current;
  return [sessionLabel(brief, t), turn].filter(Boolean).join(' · ');
}

/** A gap as shown in the standings; empty for none. */
export function gapLabel(gap: Gap | null, t: Translate): string {
  if (gap === null) return '';
  return gap.kind === 'laps' ? t('gap.laps', { count: gap.laps }) : `+${formatLapTime(gap.ms)}`;
}
