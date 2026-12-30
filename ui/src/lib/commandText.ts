// What race control's buttons say: what they do and to what, the heat, group
// or driver's run under way or the whole race, qualifying or practice. The
// questions before a command use the same words.

import type { MessageKey, Translate } from './i18n';
import { laneLabel } from './lanes';
import { entrantName, heatsOf, heatTitle, partsOf } from './meeting';
import type { Entrant, RaceCommand, Snapshot } from './protocol';
import { isCountingDown } from './startLights';

type Run = Pick<Snapshot, 'kind' | 'state' | 'meeting' | 'qualifying' | 'track'>;

type Now = Run & Partial<Pick<Snapshot, 'start_lights'>>;

/** The title of a heat or group within a sentence. */
const partKeys: Partial<Record<MessageKey, MessageKey>> = {
  'meeting.heat': 'part.heat',
  'meeting.final': 'part.final',
  'meeting.final_number': 'part.final_number',
  'qualifying.group': 'part.group',
};

/** What a button calls an entrant: a team, else the first name, which is
 * the one the views show large; in full where another has it too. */
function briefName(entrant: Entrant, entrants: readonly Entrant[]): string {
  const first = entrant.driver.first_name;
  const known = entrants.filter(({ driver }) => driver.first_name === first);
  return entrant.team || !first || known.length > 1 ? entrantName(entrant) : first;
}

/** Who drives alone now or next in a qualifying one at a time. */
function whoDrives({ qualifying: { plan, run }, track }: Run, t: Translate): string {
  if (!plan) {
    const seats = track.lanes.flatMap(({ driver, team = null, drivers }) =>
      driver ? [{ driver, team, drivers, car: null }] : [],
    );
    const lane = run[0] ?? 0;
    const entrant = seats.find(({ driver }) => driver.id === track.lanes[lane]?.driver?.id);
    return entrant ? briefName(entrant, seats) : laneLabel(track.lanes, lane, t);
  }
  const driver = plan.runs[plan.current_run ?? 0]?.seats[0]?.driver;
  const entrant = plan.entrants.find((entrant) => entrant.driver.id === driver);
  return entrant ? briefName(entrant, plan.entrants) : '–';
}

/** The heat, group or driver's run under way, or the next one between
 * them, as in "End heat 2"; only where there are several (`partsOf`). */
export function partName(snapshot: Run, t: Translate): string {
  return partOf(snapshot, t, partKeys);
}

/** The same in a question, a whole sentence: the only final has its article
 * there. */
export function partInQuestion(snapshot: Run, t: Translate): string {
  return partOf(snapshot, t, { ...partKeys, 'meeting.final': 'part.the_final' });
}

function partOf(snapshot: Run, t: Translate, keys: typeof partKeys): string {
  const parts = partsOf(snapshot);
  if (parts === 'drivers' || parts === 'lanes') {
    return t('part.driver', { name: whoDrives(snapshot, t) });
  }
  const plan = heatsOf(snapshot);
  const { key, params } = heatTitle(plan?.heats ?? [], plan?.current_heat ?? 0);
  return t(keys[key] ?? key, params);
}

/** The race, qualifying or practice, said to be the whole where it has
 * parts that end on their own. */
export function wholeName(snapshot: Run, t: Translate): string {
  const kind = t(`kind.noun.${snapshot.kind}`);
  return partsOf(snapshot) === null ? kind : t('kind.whole', { kind });
}

/** The text of the button of `command` in the lines it takes there: what it
 * acts on apart from what it does, so that the buttons stay narrow. */
export function commandLines(command: RaceCommand, snapshot: Now, t: Translate): string[] {
  return textOf(command, snapshot, t).split('\n');
}

/** Which of the lines of an end says what is done, not to what. */
export function verbLine(lines: readonly string[], snapshot: Run, t: Translate): number {
  return lines.findIndex((line) => line !== wholeName(snapshot, t));
}

/** The same on one line, for a question and its button. */
export function commandText(command: RaceCommand, snapshot: Now, t: Translate): string {
  return commandLines(command, snapshot, t).join(' ');
}

function textOf(command: RaceCommand, snapshot: Now, t: Translate): string {
  switch (command) {
    case 'start':
      return snapshot.state === 'between_runs'
        ? t('action.start_part', { part: partName(snapshot, t) })
        : t('action.start');
    case 'pause':
      return t(
        isCountingDown(snapshot.start_lights ?? null) ? 'action.cancel_start' : 'action.pause',
      );
    case 'end_run':
      return t('action.end_part', { part: partName(snapshot, t) });
    case 'discard_heat':
      return t('action.discard_part', { part: partName(snapshot, t) });
    case 'end':
    case 'restart':
    case 'discard':
      return t(`action.${command}`, { kind: wholeName(snapshot, t) });
    case 'resume':
    case 'back_to_setup':
      return t(`action.${command}`);
  }
}
