// A package of a series for tests: what the service answers for one, with
// only what a test is about.

import type {
  Driver,
  SeriesPackageContent,
  SeriesPackageItem,
  SeriesPackagePreview,
  SeriesPackageUnknown,
} from './api';

export const packageContent = (
  change: Partial<SeriesPackageContent> = {},
): SeriesPackageContent => ({
  app_version: '0.4.0',
  created_at: '2027-01-09T20:00:00Z',
  series: { uuid: 's', name: 'Winter Cup', kind: 'drivers', here: { id: 3, name: 'Winter Cup' } },
  days: 5,
  driven_days: 2,
  results: 8,
  drivers: [],
  cars: [],
  teams: [],
  ...change,
});

/** Somebody of the package not known here: `suggested` as given, or open. */
export const unknown = (
  uuid: string,
  suggested: number | null | 'open',
  candidates: number[] = [],
): SeriesPackageUnknown => ({
  uuid,
  name: `Name ${uuid}`,
  traits: {},
  suggested: suggested === 'open' ? null : suggested,
  open: suggested === 'open',
  candidates: candidates.map((id) => ({ id, name: `Here ${id}`, known: false, traits: {} })),
});

export const packageItem = (
  uuid: string,
  status: SeriesPackageItem['status'],
  change: Partial<SeriesPackageItem> = {},
): SeriesPackageItem => ({
  uuid,
  id: status === 'new' ? null : 1,
  name: `Name ${uuid}`,
  status,
  taken: status === 'new' || status === 'updated',
  required: false,
  ...change,
});

export const packagePreview = (
  change: Partial<SeriesPackagePreview> = {},
): SeriesPackagePreview => ({
  state: 'st1',
  counts: {},
  series: packageItem('s', 'unchanged'),
  days: [],
  results: [],
  drivers: [],
  cars: [],
  teams: [],
  race_profiles: [],
  notes: [],
  ...change,
});

export const driverHere = (id: number, change: Partial<Driver> = {}): Driver => ({
  id,
  first_name: `Here ${id}`,
  last_name: null,
  name: `Here ${id}`,
  short_name: `H${id}`,
  spoken_name: null,
  birth_date: null,
  photo: null,
  melody: null,
  preferred_car: null,
  connected: false,
  guest: false,
  ...change,
});
