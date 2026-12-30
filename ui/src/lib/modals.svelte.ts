// How many dialogs of the app are open (Modal.svelte counts them), for what
// must wait while one asks something.

class OpenModals {
  count = $state(0);

  /** Counts a dialog that opens; gives what to call once it closes. */
  opened(): () => void {
    this.count += 1;
    let open = true;
    return () => {
      if (open) this.count -= 1;
      open = false;
    };
  }
}

export const openModals = new OpenModals();
