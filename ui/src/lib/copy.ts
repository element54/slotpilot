// Copying a link or secret to the clipboard (CopyField.svelte): the button
// says "Copied" for a moment, then goes back; where there is no clipboard
// (plain http on the LAN is no secure context) the field's text is selected
// so that it can be copied by hand.

/** How long the button says "Copied". */
export const COPIED_SHOWN_MS = 2_000;

/** Puts `text` on the clipboard; false where that is not possible. */
export async function copyText(
  text: string,
  clipboard: Pick<Clipboard, 'writeText'> | undefined = globalThis.navigator?.clipboard,
): Promise<boolean> {
  if (clipboard === undefined) return false;
  try {
    await clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

/** Shows "Copied" with `show(true)` and takes it back after
 * `COPIED_SHOWN_MS`; a second copy before then starts the time again. The
 * returned `cancel` forgets a pending reset (the component goes away). */
export function copiedFeedback(show: (copied: boolean) => void): {
  copied: () => void;
  cancel: () => void;
} {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const cancel = () => {
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
  };
  return {
    copied() {
      cancel();
      show(true);
      timer = setTimeout(() => {
        timer = undefined;
        show(false);
      }, COPIED_SHOWN_MS);
    },
    cancel,
  };
}
