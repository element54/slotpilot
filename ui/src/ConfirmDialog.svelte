<script lang="ts">
  // The question before something that cannot be undone, in the app's
  // look instead of the browser's own dialog. Opened by `confirmDialog`
  // in lib/confirm.ts.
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

  let dialog: HTMLDialogElement;
  let cancel: HTMLButtonElement;
  let confirm: HTMLButtonElement;

  $effect(() => {
    dialog.showModal();
    (danger ? cancel : confirm).focus();
  });
</script>

<!-- Keys stay in the dialog: Escape cancels it and is no pause shortcut. -->
<dialog
  bind:this={dialog}
  class="confirm"
  aria-describedby="confirm-text"
  oncancel={(event) => {
    event.preventDefault();
    onanswer(false);
  }}
  onkeydown={(event) => event.stopPropagation()}
>
  <p id="confirm-text">{text}</p>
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
</dialog>

<style>
  .confirm {
    box-sizing: border-box;
    width: min(440px, calc(100vw - 32px));
    padding: 20px;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface);
    color: var(--fg);
  }

  .confirm::backdrop {
    background: rgb(0 0 0 / 0.45);
  }

  p {
    margin: 0 0 16px;
    line-height: 1.4;
  }

  .buttons {
    justify-content: end;
  }

  .danger {
    background: var(--button-danger);
    color: var(--button-danger-fg);
    border-color: var(--button-danger);
    font-weight: 700;
  }
</style>
