import { describe, expect, it } from 'vitest'
import { initialMenuOpen, menuFor, pageAllowed, pageFromSearch, pageUrl } from './menu'

/** The sections and their pages, as plain names. */
function outline(role: Parameters<typeof menuFor>[0]) {
  return menuFor(role).map((section) => [
    section.section,
    section.entries.map((entry) =>
      'page' in entry ? entry.page : 'view' in entry ? `view:${entry.view}` : entry.href,
    ),
  ])
}

describe('menuFor', () => {
  it('shows spectators only the public pages and the views', () => {
    expect(outline(null)).toEqual([
      ['public', ['race', 'results', 'log']],
      ['views', ['?view', 'view:tv', 'view:tower', 'view:cockpit', 'view:analysis', 'view:phone', 'view:sport', 'view:chrono', 'view:vintage']],
    ])
  })

  it('adds the race control section for race control', () => {
    expect(outline('race_control')).toEqual([
      ['public', ['race', 'results', 'log']],
      ['views', ['?view', 'view:tv', 'view:tower', 'view:cockpit', 'view:analysis', 'view:phone', 'view:sport', 'view:chrono', 'view:vintage']],
      ['race_control', ['roster', 'race_profiles']],
    ])
  })

  it('shows administrators all three sections, in order', () => {
    expect(outline('admin')).toEqual([
      ['public', ['race', 'results', 'log']],
      ['views', ['?view', 'view:tv', 'view:tower', 'view:cockpit', 'view:analysis', 'view:phone', 'view:sport', 'view:chrono', 'view:vintage']],
      ['race_control', ['roster', 'race_profiles']],
      ['admin', ['track_profiles', 'users', 'track_test', 'connector_test', 'backup']],
    ])
  })
})

describe('pageAllowed', () => {
  it('allows the public pages to everyone', () => {
    expect(pageAllowed('race', null)).toBe(true)
    expect(pageAllowed('results', null)).toBe(true)
    expect(pageAllowed('log', null)).toBe(true)
  })

  it('allows the login page only without a login', () => {
    expect(pageAllowed('login', null)).toBe(true)
    expect(pageAllowed('login', 'admin')).toBe(false)
  })

  it('allows the account page to anyone logged in', () => {
    expect(pageAllowed('account', null)).toBe(false)
    expect(pageAllowed('account', 'race_control')).toBe(true)
  })

  it('follows the roles for the other pages', () => {
    expect(pageAllowed('roster', null)).toBe(false)
    expect(pageAllowed('roster', 'race_control')).toBe(true)
    expect(pageAllowed('race_profiles', 'race_control')).toBe(true)
    expect(pageAllowed('track_profiles', 'race_control')).toBe(false)
    expect(pageAllowed('users', 'race_control')).toBe(false)
    expect(pageAllowed('track_profiles', 'admin')).toBe(true)
    expect(pageAllowed('users', 'admin')).toBe(true)
    expect(pageAllowed('track_test', 'race_control')).toBe(false)
    expect(pageAllowed('track_test', 'admin')).toBe(true)
    expect(pageAllowed('connector_test', 'race_control')).toBe(false)
    expect(pageAllowed('connector_test', 'admin')).toBe(true)
    expect(pageAllowed('backup', 'race_control')).toBe(false)
    expect(pageAllowed('backup', 'admin')).toBe(true)

  })
})

describe('initialMenuOpen', () => {
  it('keeps the choice of this browser', () => {
    expect(initialMenuOpen('closed', true)).toBe(false)
    expect(initialMenuOpen('open', false)).toBe(true)
  })

  it('is open on wide screens and closed on narrow ones by default', () => {
    expect(initialMenuOpen(null, true)).toBe(true)
    expect(initialMenuOpen(null, false)).toBe(false)
    expect(initialMenuOpen('nonsense', true)).toBe(true)
  })
})

describe('pageUrl', () => {
  it('opens race control without a page parameter', () => {
    expect(pageUrl('race')).toBe('./')
  })

  it('names every other page', () => {
    expect(pageUrl('results')).toBe('?page=results')
    expect(pageUrl('connector_test')).toBe('?page=connector_test')
  })
})

describe('pageFromSearch', () => {
  it('reads the page of a link', () => {
    expect(pageFromSearch('?page=results')).toBe('results')
    expect(pageFromSearch('?page=login')).toBe('login')
  })

  it('opens the race without a valid page', () => {
    expect(pageFromSearch('')).toBe('race')
    expect(pageFromSearch('?page=nonsense')).toBe('race')
  })

  it('reads back every page it writes', () => {
    for (const page of ['race', 'results', 'users', 'account'] as const) {
      expect(pageFromSearch(pageUrl(page).replace('./', ''))).toBe(page)
    }
  })
})
