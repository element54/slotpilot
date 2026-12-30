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
    detail,
    otherLabel,
    onanswer,
  }: {
    text: string;
    confirmLabel: string;
    cancelLabel: string;
    /** Something is deleted or thrown away: the confirm button is red and
     * cancelling has the focus. */
    danger: boolean;
    /** What follows from it, below the question. */
    detail?: string;
    /** A gentler way out than what is asked, between Cancel and it. */
    otherLabel?: string;
    onanswer: (yes: boolean | 'other') => void;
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
  <div id={`${id}-text`}>
    <p>{text}</p>
    {#if detail}
      <p>{detail}</p>
    {/if}
  </div>
  <div class="buttons">
    <button type="button" bind:this={cancel} onclick={() => onanswer(false)}>{cancelLabel}</button>
    {#if otherLabel}
      <button type="button" onclick={() => onanswer('other')}>{otherLabel}</button>
    {/if}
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
