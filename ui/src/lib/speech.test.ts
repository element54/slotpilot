import { describe, expect, it } from 'vitest'
import { translate } from './i18n'
import { SpeechQueue, speechUrl, spokenText, spokenTime, type Clip } from './speech'

describe('spokenTime', () => {
  it('says seconds with two decimals in the language', () => {
    expect(spokenTime(4_321, 'de')).toBe('4,32')
    expect(spokenTime(4_321, 'en')).toBe('4.32')
    expect(spokenTime(64_005, 'de')).toBe('64,01')
  })
})

describe('spokenText', () => {
  const names = ['Jörg Östürk', 'Max']
  const say = (event: Parameters<typeof spokenText>[0], language: 'de' | 'en' = 'de') =>
    spokenText(event, (lane) => names[lane], (key, params) => translate(language, key, params), language)

  it('says the notices with spoken times', () => {
    expect(say({ kind: 'fastest_lap', lane: 1, time_ms: 1_705 })).toBe(
      'Schnellste Runde: Max, 1,71',
    )
    expect(say({ kind: 'lead_change', lane: 0 })).toBe('Jörg Östürk übernimmt die Führung')
    expect(say({ kind: 'race_started' })).toBe('Start!')
  })

  it('says the overall winner by spoken name', () => {
    const winner = { id: 3, name: 'Anna Berg', short_name: 'ANN', spoken_name: 'Anna', photo: null }
    expect(say({ kind: 'meeting_over', winner })).toBe('Rennen beendet. Sieger: Anna')
    expect(say({ kind: 'meeting_over', winner: { ...winner, spoken_name: null } })).toBe(
      'Rennen beendet. Sieger: Anna Berg',
    )
  })

  it('says every lap time, which the notices leave out', () => {
    expect(say({ kind: 'lap_completed', lane: 0, lap: 3, time_ms: 4_321 })).toBe('Jörg Östürk, 4,32')
    expect(say({ kind: 'lap_completed', lane: 1, lap: 3, time_ms: 4_321 }, 'en')).toBe('Max, 4.32')
  })
})

describe('speechUrl', () => {
  it('asks the service for the text in the language and voice', () => {
    expect(speechUrl('de', null, 'Start!')).toBe('/api/speech?lang=de&text=Start%21')
    expect(speechUrl('en', 'en_GB-alan-low', 'A & B')).toBe(
      '/api/speech?lang=en&voice=en_GB-alan-low&text=A+%26+B',
    )
  })
})

/** Clips that end when the test says so. */
function fakePlayer() {
  const played: string[] = []
  const stopped: string[] = []
  const ends = new Map<string, () => void>()
  const load = (url: string): Clip => {
    let end = () => {}
    const done = new Promise<void>((resolve) => (end = resolve))
    return {
      play: () => {
        played.push(url)
        ends.set(url, end)
        return done
      },
      stop: () => {
        stopped.push(url)
        end()
      },
    }
  }
  const tick = () => new Promise((resolve) => setTimeout(resolve, 0))
  const end = async (url: string) => {
    ends.get(url)?.()
    await tick()
  }
  return { played, stopped, load, end, tick }
}

describe('SpeechQueue', () => {
  it('plays one announcement after the other', async () => {
    const player = fakePlayer()
    const queue = new SpeechQueue(player.load)
    queue.push('a')
    queue.push('b')
    await player.tick()
    expect(player.played).toEqual(['a'])
    await player.end('a')
    expect(player.played).toEqual(['a', 'b'])
    await player.end('b')
    queue.push('c')
    await player.tick()
    expect(player.played).toEqual(['a', 'b', 'c'])
  })

  it('drops the oldest waiting announcements when too many wait', async () => {
    const player = fakePlayer()
    const queue = new SpeechQueue(player.load, 2)
    for (const url of ['a', 'b', 'c', 'd']) queue.push(url)
    await player.tick()
    expect(player.stopped).toEqual(['b'])
    await player.end('a')
    await player.end('c')
    expect(player.played).toEqual(['a', 'c', 'd'])
  })

  it('queues a ready clip like a loaded one', async () => {
    const player = fakePlayer()
    const queue = new SpeechQueue(player.load)
    queue.push('a')
    queue.pushClip(player.load('tone'))
    await player.tick()
    await player.end('a')
    expect(player.played).toEqual(['a', 'tone'])
  })

  it('stops everything on clear and goes on with new announcements', async () => {
    const player = fakePlayer()
    const queue = new SpeechQueue(player.load)
    queue.push('a')
    queue.push('b')
    await player.tick()
    queue.clear()
    queue.push('start')
    await player.tick()
    await player.tick()
    expect(player.stopped).toEqual(['b', 'a'])
    expect(player.played).toEqual(['a', 'start'])
  })
})
