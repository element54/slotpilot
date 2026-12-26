// Speech: the voices, the speech cache, announcements prepared ahead,
// Piper voices to install and the speech settings.

import { ApiError, problemCode } from './errors';
import type { Schemas } from './schemas';

/** What the displays speak (see `SpeechSettings` of the protocol); `voices`:
 * the voice of each language by its code, a language left out has the
 * default voice. */
export type SpeechChoice = Schemas['SpeechSettingsInput'];

/** The speech settings as the service has them, with the engines it found. */
export type SpeechSettingsReply = Schemas['SpeechSettings'];

/** A voice of the service's speech output; `language` `null`: every
 * language. */
export type Voice = Schemas['Voice'];

/** What a display asks an entry of the speech table to say. */
export interface EntryRequest {
  /** The entry's id. */
  entry: string;
  language: string;
  text: string;
  /** Said only once (it holds a lap time), not worth caching. */
  once: boolean;
  /** The display has nobody to ask after this entry. */
  last: boolean;
}

/** An announcement for the service to prepare ahead. */
export type PrepareItem = Schemas['PrepareItem'];

/** How much the speech cache holds, and how far the preparation got. */
export type SpeechCache = Schemas['SpeechCache'];

/** A Piper voice of the catalogue on the internet. */
export type CatalogVoice = Schemas['CatalogVoice'];

/** A Piper voice in the service's voices folder. */
export type InstalledVoice = Schemas['InstalledVoice'];

/** The voice download under way or the last one; `error`: the server was
 * not reached, the file is not what the catalogue says, or it could not be
 * written. */
export type VoiceDownload = Schemas['DownloadStatus'];

export type InstalledVoices = Schemas['InstalledVoices'];

/** The voices that speak `language`, the default first. */
export function voicesFor(voices: Voice[], language: string): Voice[] {
  return voices.filter((voice) => voice.language === null || voice.language === language);
}
