<script lang="ts">
  // The space bar while a dialog lies over the race: it stops the cars that
  // go on behind it, wherever the focus is but in a field, and presses no
  // button of the dialog (`spaceBehindDialog`). The dialog stays as it is.
  // Once for the race page and once for a race view, so that it holds for
  // every dialog there, with the state of the race as it is by now.
  import { spaceBehindDialog } from './lib/driverChange';
  import { openModals } from './lib/modals.svelte';
  import type { Snapshot } from './lib/protocol';

  interface Props {
    snapshot: Snapshot;
    onstop: () => void;
  }

  let { snapshot, onstop }: Props = $props();

  function space(event: KeyboardEvent) {
    if (openModals.count === 0) return;
    const does = spaceBehindDialog(event, snapshot);
    if (does === null) return;
    // A button is pressed as the key goes up: that is kept from it, too.
    event.preventDefault();
    event.stopPropagation();
    if (event.type !== 'keydown' || does !== 'stop') return;
    openModals.stopped = true;
    onstop();
  }
</script>

<svelte:window onkeydowncapture={space} onkeyupcapture={space} />
