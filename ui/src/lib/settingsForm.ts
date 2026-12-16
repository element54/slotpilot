// What a settings page's save (SettingsForm.svelte) answered, turned into
// what it shows and whether the settings count as saved.
import { ok, type Outcome } from './notice';

/** A page's save answers nothing once it saved, a notice of its own (an
 * error found before asking the service, or another success), or `null`
 * when it did not save and has nothing to say (a question declined). */
export type SaveAnswer = Outcome | null | void;

export interface SaveResult {
  notice: Outcome | null;
  saved: boolean;
}

/** `savedText` is the success shown when the page says nothing else. */
export function saveResult(answer: SaveAnswer, savedText: string): SaveResult {
  if (answer === undefined) return { notice: ok(savedText), saved: true };
  if (answer === null) return { notice: null, saved: false };
  return { notice: answer, saved: answer.ok };
}
