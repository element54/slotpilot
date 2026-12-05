import type de from './de'
import type { Message } from './message'

const en: Record<keyof typeof de, Message> = {
  'status.setup': 'Ready to start',
  'status.running': 'Race running',
  'status.paused': 'Paused',
  'status.over': 'Race over',
  'mode.laps': { one: 'Lap race · {count} lap', other: 'Lap race · {count} laps' },
  'mode.time': 'Time race · {minutes} min',
  'column.position': 'Pos.',
  'column.lane': 'Lane',
  'column.laps': 'Laps',
  'column.last': 'Last',
  'column.best': 'Best',
  'column.gap': 'Gap',
  'lane.name': 'Lane {number}',
  'gap.laps': { one: '+{count} lap', other: '+{count} laps' },
  'standing.finished': 'Finished',
  'action.start': 'Start',
  'action.pause': 'Pause',
  'action.resume': 'Resume',
  'action.end': 'End with result',
  'action.discard': 'Discard',
  'action.restart': 'Restart',
  'confirm.end': 'End the race now with a result?',
  'confirm.discard': 'Discard the race? There will be no result.',
  'confirm.restart': 'Start the race again from scratch? The current standings are lost.',
  'error.bad_message': 'The message was not understood.',
  'error.not_allowed': 'Not possible right now.',
  'error.unknown_lane': 'There is no such lane.',
  'connection.lost': 'No connection to the service – reconnecting …',
  'hint.simulator': 'Simulator: keys 1–{lanes} for passes, space to pause',
  'settings.language': 'Language',
  'settings.theme.light': 'Light',
  'settings.theme.dark': 'Dark',
}

export default en
