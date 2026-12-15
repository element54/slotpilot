<script lang="ts">
  // A QR code over the whole page, as large as the window allows, with the
  // name of the view (if it is a preset) and its address below: for a
  // phone held up to a screen across the room. Closed by a click anywhere,
  // Escape or its close button.
  import { qrUrl } from './lib/api';
  import X from '@lucide/svelte/icons/x';

  let {
    link,
    name = null,
    closeLabel,
    alt,
    onclose,
  }: {
    /** What the code holds, shown below it as text. */
    link: string;
    /** The preset's name, if the link opens one. */
    name?: string | null;
    closeLabel: string;
    alt: string;
    onclose: () => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let close: HTMLButtonElement;

  $effect(() => {
    dialog.showModal();
    close.focus();
  });
</script>

<!-- Keys stay in the dialog: Escape closes it. Any click closes it, the
     code included, so a click on the backdrop needs no handling of its own. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog
  bind:this={dialog}
  class="qr-dialog"
  aria-label={name ?? alt}
  oncancel={(event) => {
    event.preventDefault();
    onclose();
  }}
  onkeydown={(event) => event.stopPropagation()}
  onclick={onclose}
>
  <button
    type="button"
    class="icon-only close"
    title={closeLabel}
    aria-label={closeLabel}
    bind:this={close}
    onclick={(event) => {
      event.stopPropagation();
      onclose();
    }}
  >
    <X />
  </button>
  <img src={qrUrl(link)} {alt} />
  {#if name}
    <p class="name">{name}</p>
  {/if}
  <p class="address">{link}</p>
</dialog>

<style>
  .qr-dialog {
    box-sizing: border-box;
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    max-width: none;
    max-height: none;
    margin: 0;
    overflow: hidden;
    padding: 16px;
    border: none;
    background: var(--bg);
    color: var(--fg);
    cursor: pointer;
  }

  .qr-dialog[open] {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
  }

  .qr-dialog::backdrop {
    background: var(--backdrop);
  }

  .close {
    position: absolute;
    top: 12px;
    right: 12px;
  }

  /* Square, as large as the window allows beside the room for the text
     below; the SVG stays crisp at any size. */
  img {
    width: min(100%, calc(100dvh - 140px));
    aspect-ratio: 1;
    height: auto;
    min-width: 0;
    border-radius: 8px;
    border: 1px solid var(--border);
  }

  p {
    margin: 0;
    text-align: center;
    overflow-wrap: anywhere;
  }

  .name {
    font-size: var(--text-xl);
    font-weight: 700;
  }

  .address {
    font-family: var(--font-mono);
    color: var(--muted);
  }
</style>
