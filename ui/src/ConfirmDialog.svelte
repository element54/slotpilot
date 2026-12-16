<script lang="ts">
  // The question before something that cannot be undone, in the app's
  // look instead of the browser's own dialog. Opened by `confirmDialog`
  // in lib/confirm.ts, on the app's dialog (Modal.svelte).
  import Modal from './Modal.svelte';

  let {
    text,
    confirmLabel,
    cancelLabel,
    danger,
    onanswer,
  }: {
    text: string;
    confirmLabel: string;
    cancelLabel: string;
    /** Something is deleted or thrown away: the confirm button is red and
     * cancelling has the focus. */
    danger: boolean;
    onanswer: (yes: boolean) => void;
  } = $props();

  const id = $props.id();
  let cancel: HTMLButtonElement;
  let confirm: HTMLButtonElement;
</script>

<Modal
  describedby={`${id}-text`}
  onclose={() => onanswer(false)}
  initialFocus={() => (danger ? cancel : confirm)}
>
  <p id={`${id}-text`}>{text}</p>
  <div class="buttons">
    <button type="button" bind:this={cancel} onclick={() => onanswer(false)}>{cancelLabel}</button>
    <button
      type="button"
      bind:this={confirm}
      class:primary={!danger}
      class:danger
      onclick={() => onanswer(true)}
    >
      {confirmLabel}
    </button>
  </div>
</Modal>
