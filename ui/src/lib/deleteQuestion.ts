// The one question before something is deleted (confirmDelete in
// lib/confirm.ts): "Delete “name”?", a line on what follows where that
// matters, a red Delete button and Cancel with the focus.
import type { Translate } from './i18n';

export interface DeleteQuestion {
  text: string;
  /** What follows from it, below the question. */
  detail?: string;
  confirm: string;
  danger: true;
}

/** The question before `name` is deleted, with `consequence` below it. */
export function deleteQuestion(t: Translate, name: string, consequence?: string): DeleteQuestion {
  return { text: t('delete.question', { name }), detail: consequence, ...deleteChoice(t) };
}

/** The buttons of a question before deleting, for one of its own words
 * (a result, an image, which have no name). */
export function deleteChoice(t: Translate): { confirm: string; danger: true } {
  return { confirm: t('action.delete'), danger: true };
}
