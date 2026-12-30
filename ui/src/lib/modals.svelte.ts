// How many dialogs of the app are open (Modal.svelte counts them), for what
// must wait while one asks something.

class OpenModals {
  count = $state(0);
  /** The race was stopped from behind them (StopBehindDialog.svelte). */
  stopped = $state(false);

  /** Counts a dialog that opens; gives what to call once it closes. */
  opened(): () => void {
    if (this.count === 0) this.stopped = false;
    this.count += 1;
    let open = true;
    return () => {
      if (open) this.count -= 1;
      open = false;
    };
  }
}

export const openModals = new OpenModals();
