// What every dialog of the app (Modal.svelte) does with the focus: it
// remembers where the focus was before the dialog opened and puts it back
// once the dialog closes, also when the dialog's component goes away.

/** What can take the focus back. */
export interface Focusable {
  focus(): void;
  /** Still in the page (a button removed meanwhile cannot take it). */
  readonly isConnected: boolean;
}

function focusable(element: unknown): element is Focusable {
  return (
    typeof element === 'object' &&
    element !== null &&
    typeof (element as Focusable).focus === 'function' &&
    'isConnected' in element
  );
}

/** Remembers `active` (the element with the focus as a dialog opens); the
 * returned function puts the focus back there, once, if it is still in the
 * page. */
export function focusReturn(active: unknown): () => void {
  let before = focusable(active) ? active : null;
  return () => {
    if (before?.isConnected) before.focus();
    before = null;
  };
}
