<script lang="ts">
  // Every dialog of the app: a modal <dialog> in the global `dialog.modal`
  // look (QrDialog its own, full-screen) with an h2 heading. Escape closes
  // it and goes no further, so it is no race control shortcut; the focus
  // moves into it and back where it was once it closes or goes away
  // (lib/modal.ts). Buttons go last in a `.buttons` row, Cancel first and
  // the primary one last.
  import type { Snippet } from 'svelte';
  import { untrack } from 'svelte';
  import { focusReturn } from './lib/modal';
  import { openModals } from './lib/modals.svelte';

  interface Props {
    /** The heading; without it, `label` names the dialog. */
    title?: string;
    label?: string;
    /** The id of what describes the dialog (a question's text). */
    describedby?: string;
    /** Escape, or the browser closed it: the page stops showing it. */
    onclose: () => void;
    /** What gets the focus as it opens; by default the browser's choice
     * (the first field or button, or one with `autofocus`). */
    initialFocus?: () => HTMLElement | null | undefined;
    /** The dialog's class: `modal`, or one of its own (QrDialog). */
    kind?: string;
    /** A click anywhere in it (QrDialog closes then). */
    onclick?: (event: MouseEvent) => void;
    children: Snippet;
  }

  let {
    title,
    label,
    describedby,
    onclose,
    initialFocus,
    kind = 'modal',
    onclick,
    children,
  }: Props = $props();

  const id = $props.id();
  let dialog: HTMLDialogElement;
  /** The focus before it opened: back there once it closes. */
  const restore = focusReturn(document.activeElement);
  /** Closed by its page, not by the browser. */
  let leaving = false;

  $effect(() =>
    untrack(() => {
      const closed = openModals.opened();
      dialog.showModal();
      initialFocus?.()?.focus();
      return () => {
        leaving = true;
        closed();
        if (dialog.open) dialog.close();
        restore();
      };
    }),
  );
</script>

<!-- Keys stay in the dialog: Escape closes it and is no pause shortcut. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog
  bind:this={dialog}
  class={kind}
  aria-labelledby={title ? `${id}-title` : undefined}
  aria-label={title ? undefined : label}
  aria-describedby={describedby}
  oncancel={(event) => {
    event.preventDefault();
    onclose();
  }}
  onclose={() => {
    if (!leaving) onclose();
  }}
  onkeydown={(event) => event.stopPropagation()}
  {onclick}
>
  {#if title}
    <h2 id={`${id}-title`}>{title}</h2>
  {/if}
  {@render children()}
</dialog>
