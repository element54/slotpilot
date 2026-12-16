// Asking before something not saved is lost: an editor (EditorPanel.svelte)
// registers a guard while it is shown; the app asks the guards before it
// changes the page or the form (side menu, links handled in place, the
// browser's back and forward buttons, a logout), and the browser asks on
// its own before the tab is closed or reloaded (`warnBeforeUnload`).
import type { MessageKey, Params } from './i18n';

/** What to ask before leaving. */
export interface LeaveQuestion {
  text: string;
  /** The button that leaves. */
  confirm: string;
  /** The button that stays. */
  cancel: string;
  /** Something is thrown away (the leaving button is red). */
  danger: boolean;
}

export interface LeaveGuard {
  /** What to ask before leaving; `null`: nothing would be lost. */
  question(): LeaveQuestion | null;
  /** Leaving was confirmed: ask no more until something changes again. */
  leave?(): void;
}

const guards = new Set<LeaveGuard>();
/** Whether a question is open, so a second one is not asked over it. */
let asking = false;

/** Asks `guard` before leaving until the returned function is called (an
 * `$effect`'s cleanup). */
export function guardLeaving(guard: LeaveGuard): () => void {
  guards.add(guard);
  return () => {
    guards.delete(guard);
  };
}

/** The question of the first guard that has one; `null`: leave freely. */
export function leaveQuestion(): LeaveQuestion | null {
  for (const guard of guards) {
    const question = guard.question();
    if (question !== null) return question;
  }
  return null;
}

/** Whether leaving is fine: at once without a question, else as `ask`
 * answers it. While a question is open, any other attempt stays. */
export async function mayLeave(
  ask: (question: LeaveQuestion) => Promise<boolean>,
): Promise<boolean> {
  const question = leaveQuestion();
  if (question === null) return true;
  if (asking) return false;
  asking = true;
  let yes: boolean;
  try {
    yes = await ask(question);
  } finally {
    asking = false;
  }
  if (yes) for (const guard of [...guards]) guard.leave?.();
  return yes;
}

/** The window's `beforeunload`: the browser asks with its own dialog
 * while a guard has a question. */
export function warnBeforeUnload(event: Pick<BeforeUnloadEvent, 'preventDefault' | 'returnValue'>) {
  if (leaveQuestion() === null) return;
  event.preventDefault();
  // Older browsers ask only when this is set.
  event.returnValue = '';
}

/** The question before unsaved changes of a form are thrown away. */
export function discardQuestion(t: (key: MessageKey, params?: Params) => string): LeaveQuestion {
  return {
    text: t('editor.discard_question'),
    confirm: t('editor.discard'),
    cancel: t('editor.keep_editing'),
    danger: true,
  };
}
