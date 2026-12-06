import { describe, expect, it } from 'vitest'
import { commandsFor } from './commands'

describe('commandsFor', () => {
  it('offers the race commands that fit the state', () => {
    expect(commandsFor('race', 'setup')).toEqual(['start'])
    expect(commandsFor('race', 'running')).toEqual(['pause', 'end', 'restart', 'discard'])
    expect(commandsFor('race', 'paused')).toEqual(['resume', 'end', 'restart', 'discard'])
    expect(commandsFor('race', 'over')).toEqual(['restart', 'discard'])
  })

  it('lets practice run like a race', () => {
    expect(commandsFor('practice', 'running')).toEqual(['pause', 'end', 'restart', 'discard'])
  })

  it('adds ending a run and starting the next one in qualifying', () => {
    expect(commandsFor('qualifying', 'running')).toEqual([
      'pause',
      'end_run',
      'end',
      'restart',
      'discard',
    ])
    expect(commandsFor('qualifying', 'paused')).toEqual([
      'resume',
      'end_run',
      'end',
      'restart',
      'discard',
    ])
    expect(commandsFor('qualifying', 'between_runs')).toEqual([
      'start',
      'end',
      'restart',
      'discard',
    ])
  })
})
