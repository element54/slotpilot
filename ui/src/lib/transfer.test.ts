import { describe, expect, it } from 'vitest'
import {
  allChoices,
  backupState,
  planProfileImport,
  profileIdFromFileName,
  replaceLists,
  rosterClashes,
  rosterNames,
  sameName,
} from './transfer'

describe('names that clash', () => {
  it('ignores case and outer spaces', () => {
    expect(sameName(' Anna Berg ', 'anna berg')).toBe(true)
    expect(sameName('Anna', 'Anna B')).toBe(false)
  })
})

describe('profile files', () => {
  it('take their id from the file name', () => {
    expect(profileIdFromFileName('club-sprint.json')).toBe('club-sprint')
    expect(profileIdFromFileName('Club Sprint.JSON')).toBe('Club Sprint')
    expect(profileIdFromFileName('a/b:c*.json')).toBe('a-b-c-')
    expect(profileIdFromFileName('..hidden.json')).toBe('hidden')
    expect(profileIdFromFileName('trailing. .json')).toBe('trailing')
    expect(profileIdFromFileName('.json')).toBe(null)
  })

  const existing = [
    { id: 'standard', profile: { name: 'Standard track' } },
    { id: 'club', profile: { name: 'Club track' } },
  ]

  it('are new if neither id nor name exists', () => {
    expect(planProfileImport('home.json', { name: 'Home' }, existing)).toEqual({
      id: 'home',
      name: 'Home',
      clash: null,
    })
  })

  it('clash with a profile of the same id, else of the same name', () => {
    expect(planProfileImport('club.json', { name: 'Other' }, existing)).toEqual({
      id: 'club',
      name: 'Other',
      clash: 'club',
    })
    // Replacing goes to the profile with that name, under its id.
    expect(planProfileImport('copy.json', { name: ' club TRACK' }, existing)).toEqual({
      id: 'copy',
      name: ' club TRACK',
      clash: 'club',
    })
  })

  it('without a usable file name get a fixed id', () => {
    expect(planProfileImport('.json', { name: 'Home' }, existing).id).toBe('imported')
  })
})

describe('roster files', () => {
  const file = {
    format: 'slotpilot.roster',
    version: 1,
    drivers: [
      { name: 'Anna', short_name: 'ANN' },
      { name: 'Bert', short_name: 'BER' },
    ],
    cars: [{ name: 'GT3' }],
  }

  it('are recognised by format and version', () => {
    expect(rosterNames(file)).toEqual({ drivers: ['Anna', 'Bert'], cars: ['GT3'] })
    expect(rosterNames({ ...file, format: 'slotpilot.track' })).toBe(null)
    expect(rosterNames({ ...file, version: 2 })).toBe(null)
    expect(rosterNames({ ...file, drivers: 'x' })).toBe(null)
    expect(rosterNames(null)).toBe(null)
  })

  it('clash where a driver or car of that name exists', () => {
    const clashes = rosterClashes(
      { drivers: ['Anna', 'Bert', 'anna'], cars: ['GT3'] },
      [{ name: 'ANNA ' }],
      [{ name: 'gt3' }],
    )
    expect(clashes).toEqual([
      { key: 'driver:anna', kind: 'driver', name: 'Anna' },
      { key: 'car:gt3', kind: 'car', name: 'GT3' },
    ])
  })

  it('send the names to replace; the rest is skipped', () => {
    const clashes = rosterClashes({ drivers: ['Anna', 'Bert'], cars: ['GT3'] }, [
      { name: 'Anna' },
      { name: 'Bert' },
    ], [{ name: 'GT3' }])
    const choices = { ...allChoices(clashes, 'skip'), 'driver:bert': 'replace' as const }
    expect(replaceLists(clashes, choices)).toEqual({ drivers: ['Bert'], cars: [] })
    expect(replaceLists(clashes, allChoices(clashes, 'replace'))).toEqual({
      drivers: ['Anna', 'Bert'],
      cars: ['GT3'],
    })
  })
})

describe('restoring a backup', () => {
  it('needs a file, the confirmation and setup', () => {
    expect(backupState({ file: true, confirmed: true, inSetup: true, busy: false })).toBe('ready')
    expect(backupState({ file: false, confirmed: true, inSetup: true, busy: false })).toBe(
      'no_file',
    )
    expect(backupState({ file: true, confirmed: false, inSetup: true, busy: false })).toBe(
      'unconfirmed',
    )
    expect(backupState({ file: true, confirmed: true, inSetup: false, busy: false })).toBe(
      'not_in_setup',
    )
    expect(backupState({ file: true, confirmed: true, inSetup: true, busy: true })).toBe('busy')
  })
})
