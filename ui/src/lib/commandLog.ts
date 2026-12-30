// The log of race control's commands: who did what, in words, and the
// pages of it as the list puts them together.

import type {
  CommandGiver,
  CommandLogEntry,
  CommandLogPage,
  CommandRun,
  LoggedCommand,
} from './api';
import { correctionText } from './corrections';
import type { Translate } from './i18n';
import { laneNumber } from './lanes';
import { resultPenaltyText } from './penalties';
import { raceProfileName, resultTitle, withName } from './results';

/** Who gave a command, API tokens marked as such; empty without a login. */
export function giverText(by: CommandGiver | null | undefined, t: Translate): string {
  if (by === null || by === undefined) return '';
  return by.token ? t('command_log.token', { name: by.name }) : by.name;
}

/** What race control did, in words; groups and single runs of a qualifying
 * are discarded by the command that heats are. */
export function commandAction({ action, run }: LoggedCommand, t: Translate): string {
  return action === 'discard_heat' && run.kind === 'qualifying'
    ? t('command_log.action.discard_run')
    : t(`command_log.action.${action}`);
}

/** The run a command was about, e.g. "Race in heats: heat 2 · Ten laps",
 * after its name if it has one: "Club race · Heat 2 · Ten laps". */
export function commandRun(run: CommandRun, t: Translate): string {
  const kind = { kind: run.kind, mini: run.mini, heat: null };
  const number = run.mini ? null : run.heat;
  // A run of a qualifying, a group or a single driver's, or a heat.
  const inQualifying = run.kind === 'qualifying';
  const title =
    number === null
      ? resultTitle(kind, t)
      : t(inQualifying ? 'command_log.qualifying_run' : 'results.kind.heat', { number });
  const named =
    run.name === null
      ? title
      : number === null
        ? resultTitle(kind, t, run.name)
        : withName(run.name, inQualifying ? title : t('results.part.heat', { number }), t);
  const profile = raceProfileName(
    { mini: run.mini, race_profile: { id: '', name: run.race_profile } },
    t,
  );
  return profile === '' || profile === title ? named : `${named} · ${profile}`;
}

/** The lane, team and driver a command was about; empty for the run. */
export function commandSubject(command: LoggedCommand, t: Translate): string {
  return [command.lane === null ? null : laneNumber(t, command.lane), command.team, command.driver]
    .filter((part) => part !== null)
    .join(' · ');
}

/** The penalty or correction given or taken back, in words. */
export function commandDetail({ penalty, correction }: LoggedCommand, t: Translate): string {
  if (penalty !== null) {
    const text = resultPenaltyText(penalty.penalty, t);
    return penalty.name === null ? text : `${text} (${penalty.name})`;
  }
  return correction === null ? '' : correctionText(correction, t);
}

/** The entries loaded so far with those of `latest`, the newest page read
 * again: new ones come first. If more came than the page holds, or the
 * service dropped old ones, it is `latest` alone. */
export function mergeLatest(loaded: CommandLogPage, latest: CommandLogPage): CommandLogPage {
  const oldest = latest.entries.at(-1)?.id;
  if (latest.older === null || oldest === undefined) return latest;
  if (!loaded.entries.some((entry) => entry.id === oldest)) return latest;
  const before = loaded.entries.filter((entry) => entry.id < oldest);
  return { entries: [...latest.entries, ...before], older: loaded.older };
}

/** The saved results `entries` tell were deleted. */
export function deletedResults(entries: readonly CommandLogEntry[]): Set<number> {
  return new Set(
    entries
      .filter((entry) => entry.command.action === 'delete_result')
      .map((entry) => entry.command.run.result)
      .filter((id) => id !== null),
  );
}

/** Whether keeping entries for `next` days instead of `now` (`null`: for
 * good) deletes some that would have stayed. */
export function deletesMore(now: number | null, next: number | null): boolean {
  return next !== null && (now === null || next < now);
}
