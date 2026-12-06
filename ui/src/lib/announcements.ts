import { formatLapTime } from './format'
import type { MessageKey, Params } from './i18n'
import type { Announcement } from './protocol'

/** The text shown for a race event, or `null` for events not shown (every
 * lap time; a display setting for it comes with the speech output).
 * `name(lane)` is what the views call a lane, e.g. its driver. */
export function announcementText(
  event: Announcement,
  name: (lane: number) => string,
  t: (key: MessageKey, params?: Params) => string,
): string | null {
  switch (event.kind) {
    case 'lap_completed':
      return null
    case 'race_over':
      return event.winner === null
        ? t('announce.race_over')
        : t('announce.race_over_winner', { name: name(event.winner) })
    case 'personal_best':
    case 'fastest_lap':
      return t(`announce.${event.kind}`, {
        name: name(event.lane),
        time: formatLapTime(event.time_ms),
      })
    case 'lead_change':
    case 'final_lap':
      return t(`announce.${event.kind}`, { name: name(event.lane) })
    case 'finished':
      return t('announce.finished', { name: name(event.lane), position: event.position })
    default:
      return t(`announce.${event.kind}`)
  }
}
