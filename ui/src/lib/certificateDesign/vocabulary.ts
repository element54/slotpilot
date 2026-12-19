// What a certificate design's texts may name in braces (lib/placeholders.ts):
// the values of a certificate and the words of the page's language. The
// service checks texts against the same lists
// (`PLACEHOLDERS` and `WORDS` in crates/slotpilot-store/src/certificate_file.rs,
// held in step by a test there). Names a race view's texts would share
// (`name`, `car`, `event`, `location`, `date`, `run`) mean the same there.

import type { MessageKey } from '../i18n';
import type { Vocabulary } from '../placeholders';

/** The values, each with the formats it may be given in. */
export const CERTIFICATE_PLACEHOLDERS = {
  /** The place as an ordinal ("1st"). */
  place: [],
  /** The driver's or the team's name. */
  name: [],
  /** A team's drivers, joined by " · " (`comma`: by ", "); empty for a
   * driver alone. */
  drivers: ['comma'],
  car: [],
  /** What the run was. */
  run: [],
  event: [],
  location: [],
  date: [],
  /** The signature's caption, e.g. "Race control". */
  signature: [],
  /** Where and when: "Club track, 13 June 2026", or the one there is. */
  location_date: [],
} as const satisfies Record<string, readonly string[]>;

/** The words, `{t:word}`, by the message each is. `entrant` is "Driver"
 * or "Team", as the certificate is for one or the other. */
export const CERTIFICATE_WORDS = {
  title: 'certificate.title',
  place: 'certificate.place',
  placing: 'certificate.placing',
  date: 'certificate.date',
  awarded_to: 'certificate.awarded_to',
  driven_by: 'certificate.driven_by',
  cheer: 'certificate.cheer',
  result: 'certificate.result',
  slot_car_race: 'certificate.slot_car_race',
  where_when: 'certificate.where_when',
  where_when_short: 'certificate.where_when_short',
  document: 'certificate.row.document',
  race: 'certificate.row.event',
  driver: 'certificate.row.driver',
  team: 'certificate.row.team',
  entrant: 'certificate.row.driver',
  confirmed: 'certificate.row.confirmed',
} as const satisfies Record<string, MessageKey>;

export type CertificateWord = keyof typeof CERTIFICATE_WORDS;

/** What a certificate's text may name. */
export const certificateVocabulary: Vocabulary = {
  names: CERTIFICATE_PLACEHOLDERS,
  words: Object.keys(CERTIFICATE_WORDS),
};
