import { formatLapTime } from './format'
import type { MessageKey, Params } from './i18n'
import type { Announcement } from './protocol'

/** The text shown for a race event, or `null` for events not shown (every
 * lap time, which only speech output announces). `name(lane)` is what the
 * views call a lane, e.g. its driver; `time` writes a lap time. */
export function announcementText(
  event: Announcement,
  name: (lane: number) => string,
  t: (key: MessageKey, params?: Params) => string,
  time: (ms: number) => string = formatLapTime,
): string | null {
  switch (event.kind) {
    case 'lap_completed':
      return null
    case 'race_over':
      return event.winner === null
        ? t('announce.race_over')
        : t('announce.race_over_winner', { name: name(event.winner) })
    case 'heat_over':
      return t('announce.heat_over', { heat: event.heat })
    case 'meeting_over':
      return event.winner === null
        ? t('announce.race_over')
        : t('announce.race_over_winner', { name: event.winner.name })
    case 'personal_best':
    case 'fastest_lap':
      return t(`announce.${event.kind}`, {
        name: name(event.lane),
        time: time(event.time_ms),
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
