// Asking before something that cannot be undone (ConfirmDialog.svelte).
import { mount, unmount } from 'svelte';
import ConfirmDialog from '../ConfirmDialog.svelte';
import { deleteQuestion } from './deleteQuestion';
import type { MessageKey, Params } from './i18n';
import { mayLeave } from './leaveGuard';

interface ConfirmOptions {
  /** The confirm button's text; by default "OK". */
  confirm?: string;
  /** The cancel button's text; by default "Cancel". */
  cancel?: string;
  /** Something is deleted or thrown away. */
  danger?: boolean;
  /** What follows from it, below the question. */
  detail?: string;
}

/** Asks `text` in a dialog of the app; true if confirmed. The focus goes
 * back where it was (Modal.svelte). */
export function confirmDialog(
  t: (key: MessageKey, params?: Params) => string,
  text: string,
  options: ConfirmOptions = {},
): Promise<boolean> {
  return new Promise((resolve) => {
    const dialog = mount(ConfirmDialog, {
      target: document.body,
      props: {
        text,
        confirmLabel: options.confirm ?? t('action.ok'),
        cancelLabel: options.cancel ?? t('action.cancel'),
        danger: options.danger ?? false,
        detail: options.detail,
        onanswer: (yes: boolean) => {
          void unmount(dialog);
          resolve(yes);
        },
      },
    });
  });
}

/** Asks before `name` is deleted, in the one wording of every delete
 * (lib/deleteQuestion.ts), with `consequence` below it; true if confirmed. */
export function confirmDelete(
  t: (key: MessageKey, params?: Params) => string,
  name: string,
  consequence?: string,
): Promise<boolean> {
  const question = deleteQuestion(t, name, consequence);
  return confirmDialog(t, question.text, question);
}

/** Whether leaving what is shown is fine: asks the leave guard's question
 * (lib/leaveGuard.ts) in the app's dialog if there is one. */
export function confirmLeaving(t: (key: MessageKey, params?: Params) => string): Promise<boolean> {
  return mayLeave((question) => confirmDialog(t, question.text, question));
}
