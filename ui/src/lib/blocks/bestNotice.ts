// The block `best-notice`: a new track record, fastest lap or (if wished)
// personal best, large, for a while after the race event came
// (`ViewApi.onAnnouncement`), as the foot of the TV big screen shows the
// newest race event; in between, if wished, the fastest lap of the run. A
// lesser notice does not take the place of a greater one still shown: the
// track record's fastest lap comes as an event of its own.

import type { FormDescription, FormValues } from '../form/described';
import type { MessageKey } from '../i18n';
import type { Announcement } from '../protocol';
import { isOn, switchSetting } from './settings';

/** Its own settings: personal bests too (off), and the fastest lap of the
 * run while there is no notice. */
export const bestNoticeSettings: FormDescription = [
  switchSetting('personal', 'blocks.best_notice.personal', false),
  switchSetting('fastest', 'blocks.best_notice.fastest'),
];

/** How long a notice shows. */
export const NOTICE_SHOWN_MS = 10_000;

/** The race events it notices, the greatest first. */
const kinds = ['track_record', 'fastest_lap', 'personal_best'] as const;
export type NoticeKind = (typeof kinds)[number];

/** A notice: what, of which lane, the lap time and when it came (in the
 * time of `now`). */
export interface Notice {
  kind: NoticeKind;
  lane: number;
  ms: number;
  at: number;
}

/** What it says above the time. */
export const noticeCaption: Record<NoticeKind, MessageKey> = {
  track_record: 'winner.track_record',
  fastest_lap: 'view.fastest_lap',
  personal_best: 'blocks.best_notice.personal_caption',
};

/** Whether `notice` still shows at `now`. */
export function noticeShows(notice: Notice | null, now: number): notice is Notice {
  return notice !== null && now - notice.at < NOTICE_SHOWN_MS;
}

/** The notice after the race event `event` came at `now`, `shown` being
 * the one before. */
export function heardNotice(
  shown: Notice | null,
  event: Announcement,
  now: number,
  options: Readonly<FormValues>,
): Notice | null {
  const kind = (kinds as readonly string[]).includes(event.kind)
    ? (event.kind as NoticeKind)
    : null;
  if (kind === null || (kind === 'personal_best' && !isOn(options, 'personal', false))) {
    return shown;
  }
  if (noticeShows(shown, now) && kinds.indexOf(shown.kind) < kinds.indexOf(kind)) return shown;
  const { lane, time_ms: ms } = event as Extract<Announcement, { kind: NoticeKind }>;
  return { kind, lane, ms, at: now };
}
