// Asking before something that cannot be undone (ConfirmDialog.svelte),
// before the plugins of a package are approved (PluginApproval.svelte), who
// a name typed in setup is (NamesakeDialog.svelte), and for the metre laps
// missing before a race ends early (EndRaceDialog.svelte).
import { mount, unmount } from 'svelte';
import ConfirmDialog from '../ConfirmDialog.svelte';
import EndRaceDialog from '../EndRaceDialog.svelte';
import NamesakeDialog from '../NamesakeDialog.svelte';
import PluginApproval from '../PluginApproval.svelte';
import type { ApprovalWithdrawn, Plugin } from './api';
import { deleteQuestion } from './deleteQuestion';
import type { Namesake, NamesakeAnswer } from './guests';
import type { MessageKey, Params } from './i18n';
import { mayLeave } from './leaveGuard';
import type { DriverMetreLap, Snapshot } from './protocol';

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

/** The question in a dialog of the app, with a button for something `other`
 * than what is asked if it has a text. */
function ask(
  t: (key: MessageKey, params?: Params) => string,
  text: string,
  options: ConfirmOptions,
  other?: string,
): Promise<boolean | 'other'> {
  return new Promise((resolve) => {
    const dialog = mount(ConfirmDialog, {
      target: document.body,
      props: {
        text,
        confirmLabel: options.confirm ?? t('action.ok'),
        cancelLabel: options.cancel ?? t('action.cancel'),
        danger: options.danger ?? false,
        detail: options.detail,
        otherLabel: other,
        onanswer: (answer: boolean | 'other') => {
          void unmount(dialog);
          resolve(answer);
        },
      },
    });
  });
}

/** Asks `text` in a dialog of the app; true if confirmed. The focus goes
 * back where it was (Modal.svelte). */
export function confirmDialog(
  t: (key: MessageKey, params?: Params) => string,
  text: string,
  options: ConfirmOptions = {},
): Promise<boolean> {
  return ask(t, text, options).then((answer) => answer === true);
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

/** `confirmDelete` with a gentler way out beside it, called `other`:
 * `'other'` if that is chosen. */
export function confirmDeleteOr(
  t: (key: MessageKey, params?: Params) => string,
  name: string,
  consequence: string,
  other: string,
): Promise<boolean | 'other'> {
  const question = deleteQuestion(t, name, consequence);
  return ask(t, question.text, question, other);
}

/** Whether leaving what is shown is fine: asks the leave guard's question
 * (lib/leaveGuard.ts) in the app's dialog if there is one. */
export function confirmLeaving(t: (key: MessageKey, params?: Params) => string): Promise<boolean> {
  return mayLeave((question) => confirmDialog(t, question.text, question));
}

/** Asks before the plugins of the package `name` (`version`) are
 * approved, naming each of `plugins` with what it brings and the rights it
 * asks for, and that their code runs with the login of whoever looks at
 * it, marking what a replaced package asks for beyond the approval it lost
 * (`withdrawn`); true if the administrator approves them. */
export function confirmApproval(
  t: (key: MessageKey, params?: Params) => string,
  language: string,
  { name, version }: { name: string; version: string | null },
  plugins: Plugin[],
  withdrawn: ApprovalWithdrawn | null = null,
): Promise<boolean> {
  return new Promise((resolve) => {
    const dialog = mount(PluginApproval, {
      target: document.body,
      props: {
        t,
        language,
        name,
        version,
        plugins,
        withdrawn,
        onanswer: (yes: boolean) => {
          void unmount(dialog);
          resolve(yes);
        },
      },
    });
  });
}

/** Asks who `name`, typed in setup, is: one of `namesakes` or a new guest;
 * `null` if cancelled. */
export function askNamesake(
  t: (key: MessageKey, params?: Params) => string,
  name: string,
  namesakes: Namesake[],
): Promise<NamesakeAnswer | null> {
  return new Promise((resolve) => {
    const dialog = mount(NamesakeDialog, {
      target: document.body,
      props: {
        t,
        name,
        namesakes,
        onanswer: (answer: NamesakeAnswer | null) => {
          void unmount(dialog);
          resolve(answer);
        },
      },
    });
  });
}

/** Asks for the metre laps still missing before the race of `snapshot` ends
 * now (`openMetreLapFields`), which also asks whether it shall; `null` if it
 * goes on. */
export function askMetreLaps(
  t: (key: MessageKey, params?: Params) => string,
  snapshot: Pick<
    Snapshot,
    'kind' | 'meeting' | 'open_metre_lap_lanes' | 'qualifying' | 'state' | 'track'
  >,
): Promise<DriverMetreLap[] | null> {
  return new Promise((resolve) => {
    const dialog = mount(EndRaceDialog, {
      target: document.body,
      props: {
        t,
        snapshot,
        onanswer: (answer: DriverMetreLap[] | null) => {
          void unmount(dialog);
          resolve(answer);
        },
      },
    });
  });
}
