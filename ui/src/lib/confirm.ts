// Asking before something that cannot be undone (ConfirmDialog.svelte).
import { mount, unmount } from 'svelte';
import ConfirmDialog from '../ConfirmDialog.svelte';
import type { MessageKey, Params } from './i18n';
import { mayLeave } from './leaveGuard';

interface ConfirmOptions {
  /** The confirm button's text; by default "OK". */
  confirm?: string;
  /** The cancel button's text; by default "Cancel". */
  cancel?: string;
  /** Something is deleted or thrown away. */
  danger?: boolean;
}

/** Asks `text` in a dialog of the app; true if confirmed. The focus goes
 * back where it was. */
export function confirmDialog(
  t: (key: MessageKey, params?: Params) => string,
  text: string,
  options: ConfirmOptions = {},
): Promise<boolean> {
  const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  return new Promise((resolve) => {
    const dialog = mount(ConfirmDialog, {
      target: document.body,
      props: {
        text,
        confirmLabel: options.confirm ?? t('action.ok'),
        cancelLabel: options.cancel ?? t('action.cancel'),
        danger: options.danger ?? false,
        onanswer: (yes: boolean) => {
          void unmount(dialog);
          before?.focus();
          resolve(yes);
        },
      },
    });
  });
}

/** Whether leaving what is shown is fine: asks the leave guard's question
 * (lib/leaveGuard.ts) in the app's dialog if there is one. */
export function confirmLeaving(t: (key: MessageKey, params?: Params) => string): Promise<boolean> {
  return mayLeave((question) => confirmDialog(t, question.text, question));
}
