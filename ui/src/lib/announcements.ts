import { shownName } from './driverNames';
import { formatLapTime, formatStand } from './format';
import type { Language, MessageKey, Params } from './i18n';
import { penaltyText } from './penalties';
import { isRace, type Announcement, type SessionKind } from './protocol';
import { refusalText } from './startButtons';
import { changeIn } from './teams';
import { formatTopSpeed } from './timing';

/** The text shown for a race event, or `null` for events not shown (every
 * lap time, which only speech output announces). `name(lane)` is what the
 * views call a lane, e.g. its driver; `language` is that of `t`; `time`
 * writes a lap time; `groups`: a qualifying is driven in groups. */
export function announcementText(
  event: Announcement,
  name: (lane: number) => string,
  t: (key: MessageKey, params?: Params) => string,
  language: Language,
  time: (ms: number) => string = formatLapTime,
  session: SessionKind = 'race',
  groups = false,
): string | null {
  // Practice and qualifying are not called a race.
  if (session === 'qualifying') {
    switch (event.kind) {
      case 'fastest_lap':
        return t('announce.qualifying_best', {
          name: name(event.lane),
          time: time(event.time_ms),
        });
      case 'race_over':
        if (event.winner !== null) {
          return t('announce.qualifying_over_pole', { name: name(event.winner) });
        }
        break;
      // The same of one whose drivers take turns: who is on pole may not be
      // on the track.
      case 'meeting_over':
        return event.winner === null
          ? t('announce.session_over', { kind: t('kind.qualifying') })
          : t('announce.qualifying_over_pole', { name: shownName(event.winner) });
      case 'heat_discarded':
        return groups
          ? t('announce.qualifying_group_discarded', { group: event.heat })
          : t('announce.qualifying_run_discarded', { run: event.heat });
    }
  }
  if (!isRace(session)) {
    const kind = t(`kind.${session}`);
    switch (event.kind) {
      case 'race_paused':
        return t('announce.session_paused', { kind });
      case 'race_discarded':
        return t('announce.session_discarded', { kind });
      case 'race_over':
        return event.winner === null
          ? t('announce.session_over', { kind })
          : t('announce.session_over_first', { kind, name: name(event.winner) });
      // The best driver of a practice has no lane any more.
      case 'meeting_over':
        return event.winner === null
          ? t('announce.session_over', { kind })
          : t('announce.session_over_first', { kind, name: shownName(event.winner) });
    }
  }
  switch (event.kind) {
    case 'lap_completed':
      return null;
    case 'race_over':
      return event.winner === null
        ? t('announce.race_over')
        : t('announce.race_over_winner', { name: name(event.winner) });
    case 'heat_over':
    case 'heat_discarded':
      return t(`announce.${event.kind}`, { heat: event.heat });
    case 'meeting_over':
      return event.winner === null
        ? t('announce.race_over')
        : t('announce.race_over_winner', { name: shownName(event.winner) });
    case 'personal_best':
    case 'fastest_lap':
    case 'track_record':
      return t(`announce.${event.kind}`, {
        name: name(event.lane),
        time: time(event.time_ms),
      });
    case 'driver_change':
      return t('announce.driver_change', { name: shownName(event.driver) });
    case 'driver_change_due':
      return t('announce.driver_change_due', {
        team: event.team.name,
        name: shownName(event.driver),
      });
    case 'driver_change_rule':
      return t(`announce.change_rule.${event.rule}`, {
        name: name(event.lane),
        driver: event.driver ? shownName(event.driver) : '',
      });
    case 'driver_change_soon':
      return t('announce.driver_change_soon', {
        team: event.team.name,
        time: changeIn(event.in_s, t),
        name: shownName(event.driver),
      });
    case 'pit_stop':
      return t('announce.pit_stop', {
        name: name(event.lane),
        duration: formatStand(event.stood_ms),
      });
    case 'lane_go':
      return t('announce.lane_go', { lane: event.lane + 1, name: name(event.lane) });
    case 'best_start':
      return t('announce.best_start', {
        name: name(event.lane),
        time: time(event.reaction_ms),
      });
    case 'top_speed':
      return t('announce.top_speed', {
        name: name(event.lane),
        speed: formatTopSpeed(event.speed_mm_s, event.scale),
      });
    case 'lead_change':
    case 'final_lap':
    case 'fuel_empty':
    case 'knockout_warning':
    case 'knocked_out':
      return t(`announce.${event.kind}`, { name: name(event.lane) });
    case 'fuel_low':
      return t('announce.fuel_low', { name: name(event.lane), percent: event.percent });
    case 'tires_low':
      return t('announce.tires_low', { name: name(event.lane), percent: event.percent });
    case 'tires_worn':
      return t('announce.tires_worn', { name: name(event.lane) });
    case 'tires_changed':
      return t(event.rain ? 'announce.tires_changed_rain' : 'announce.tires_changed', {
        name: name(event.lane),
      });
    case 'rain_coming':
    case 'rain_ending':
      return t(`announce.${event.kind}`, { seconds: Math.round(event.in_ms / 1_000) });
    case 'penalty':
      return t('announce.penalty', {
        name: name(event.lane),
        penalty: penaltyText(event.penalty, t),
      });
    case 'stop_and_go_served':
      return t('announce.stop_and_go_served', { name: name(event.lane) });
    case 'qualifying_run_over':
      return t('announce.qualifying_run_over', {
        name: name(event.lane),
        position: event.position,
      });
    case 'qualifying_group_over':
      return event.leader === null
        ? t('announce.qualifying_group_over', { group: event.group })
        : t('announce.qualifying_group_over_leader', {
            group: event.group,
            name: shownName(event.leader),
          });
    case 'all_ready':
      return t('announce.all_ready');
    case 'start_refused':
      return t('announce.start_refused', { reason: refusalText(event.reason, t) });
    case 'chaos_called':
      return event.lane === null
        ? t('announce.chaos_called_general')
        : t('announce.chaos_called', {
            // One press of a button that several lanes share.
            name: new Intl.ListFormat(language).format(
              (event.rows ?? event.lanes ?? [event.lane]).map(name),
            ),
          });
    case 'finished':
      return t('announce.finished', { name: name(event.lane), position: event.position });
    case 'false_start':
      return t(event.aborted ? 'announce.false_start_aborted' : 'announce.false_start', {
        name: name(event.lane),
      });
    default:
      return t(`announce.${event.kind}`);
  }
}
