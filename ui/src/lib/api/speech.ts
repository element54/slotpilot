// Speech: the voices, the speech cache, announcements prepared ahead,
// Piper voices to install and the speech settings.

import { ApiError, problemCode } from './errors';
import { LayoutsApi } from './layouts';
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

/** An announcement for the service to prepare ahead; `voice` `null`: the
 * language's default voice. */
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

export class SpeechApi extends LayoutsApi {
  /** The voices that can speak now; needs no login. */
  async voices(): Promise<Voice[]> {
    const reply: Schemas['Voices'] = await this.request('GET', '/api/speech/voices');
    return reply.voices;
  }

  /** The service's speech of `text` as a WAV file, for testing; `voice`
   * `null`: the language's default. */
  async speak(language: string, voice: string | null, text: string): Promise<Blob> {
    const params = new URLSearchParams({ lang: language });
    if (voice !== null) params.set('voice', voice);
    params.set('text', text);
    let response: Response;
    try {
      response = await this.fetch(`/api/speech?${params}`, {
        method: 'GET',
        credentials: 'same-origin',
      });
    } catch {
      throw new ApiError('network');
    }
    if (response.ok) return response.blob();
    throw new ApiError(problemCode(await response.json().catch(() => null)));
  }

  /** How much the speech cache holds (administrators). */
  speechCache(): Promise<SpeechCache> {
    return this.request('GET', '/api/settings/speech/cache');
  }

  /** Throws the speech cache away (administrators). */
  clearSpeechCache(): Promise<void> {
    return this.request('DELETE', '/api/settings/speech/cache');
  }

  /** The announcements the service prepares ahead (race control). */
  prepareSpeech(items: PrepareItem[]): Promise<void> {
    return this.request('PUT', '/api/speech/prepare', {
      items,
    } satisfies Schemas['SpeechToPrepare']);
  }

  /** The voices of the Piper catalogue on the internet (administrators). */
  async voiceCatalog(): Promise<CatalogVoice[]> {
    const reply: Schemas['VoiceCatalog'] = await this.request(
      'GET',
      '/api/settings/speech/catalog',
    );
    return reply.voices;
  }

  /** The installed Piper voices and the download under way or the last one. */
  installedVoices(): Promise<InstalledVoices> {
    return this.request('GET', '/api/settings/speech/installed');
  }

  /** Starts downloading a voice of the catalogue in the service. */
  downloadVoice(id: string): Promise<VoiceDownload> {
    return this.request('POST', `/api/settings/speech/voices/${encodeURIComponent(id)}/download`);
  }

  /** Installs a Piper model (`.onnx`) with its config (`.onnx.json`). */
  uploadVoice(model: File, config: File): Promise<InstalledVoice> {
    const form = new FormData();
    form.append('model', model, model.name);
    form.append('config', config, config.name);
    return this.send('POST', '/api/settings/speech/voices/upload', { body: form });
  }

  /** Removes an installed Piper voice. */
  deleteVoice(id: string): Promise<void> {
    return this.request('DELETE', `/api/settings/speech/voices/${encodeURIComponent(id)}`);
  }

  /** What the displays speak and with which voice (administrators only). */
  speechSettings(): Promise<SpeechSettingsReply> {
    return this.request('GET', '/api/settings/speech');
  }

  setSpeechSettings(settings: SpeechChoice): Promise<SpeechSettingsReply> {
    return this.request('PUT', '/api/settings/speech', settings);
  }
}
