<script lang="ts">
  // A small ⓘ button beside a label, legend or heading whose help text
  // shows in a small box below it: while the mouse is over the button (or
  // the box), or the keyboard's focus is on it; a click or tap keeps it
  // open until the next click, a click elsewhere or Escape. One look and
  // behaviour for every such help (`.help-tip*` in app.css), logic in
  // lib/helpTip.ts. Never put it inside a <label>: its name would become
  // part of the field's. The box lies in the top layer where the browser
  // has the Popover API (else fixed above the page), so no scrolling frame
  // of a table clips it.
  import type { Snippet } from 'svelte';
  import Info from '@lucide/svelte/icons/info';
  import type { Translate } from './lib/i18n';
  import {
    LEAVE_DELAY_MS,
    helpAfter,
    helpClosed,
    helpOpened,
    helpPlace,
    type HelpEvent,
    type HelpState,
  } from './lib/helpTip';

  interface Props {
    t: Translate;
    /** The help text; line breaks in it stay. */
    text?: string;
    /** What the help is about, for the button's name ("Help: …"); without
     * it the button is named "Help". */
    topic?: string;
    /** Richer content instead of `text`. */
    children?: Snippet;
  }

  let { t, text, topic, children }: Props = $props();

  const id = $props.id();
  let phase = $state<HelpState>('closed');
  const open = $derived(phase !== 'closed');
  let button = $state<HTMLButtonElement | null>(null);
  let box = $state<HTMLElement | null>(null);
  let leaving: ReturnType<typeof setTimeout> | undefined;

  function on(event: HelpEvent) {
    clearTimeout(leaving);
    phase = helpAfter(phase, event);
  }

  const close = () => on({ kind: 'close' });

  /** The mouse came over the button or the box; touch has no hover. */
  function pointerenter(event: PointerEvent) {
    if (event.pointerType === 'mouse') on({ kind: 'enter' });
  }

  function pointerleave(event: PointerEvent) {
    if (event.pointerType !== 'mouse') return;
    clearTimeout(leaving);
    leaving = setTimeout(() => (phase = helpAfter(phase, { kind: 'leave' })), LEAVE_DELAY_MS);
  }

  function focus() {
    // Only the keyboard's focus shows it; a click focuses the button too.
    if (button?.matches(':focus-visible')) on({ kind: 'enter' });
  }

  function focusout(event: FocusEvent) {
    const to = event.relatedTarget as Node | null;
    if (to && (button?.contains(to) || box?.contains(to))) return;
    on(to ? { kind: 'close' } : { kind: 'leave' });
  }

  function click(event: MouseEvent) {
    event.preventDefault();
    // A click by Enter or Space has no pointer position (detail 0).
    on({ kind: 'click', keyboard: event.detail === 0 });
  }

  function position() {
    if (!button || !box) return;
    // Measured at the window's corner, where nothing narrows it.
    box.style.left = '0px';
    box.style.top = '0px';
    const place = helpPlace(
      button.getBoundingClientRect(),
      { width: box.offsetWidth, height: box.offsetHeight },
      { width: document.documentElement.clientWidth, height: window.innerHeight },
    );
    box.style.left = `${place.left}px`;
    box.style.top = `${place.top}px`;
  }

  // While open: in the top layer, placed and following the button, the
  // only help open, closed by a click elsewhere or Escape.
  $effect(() => {
    if (!open || !box) return;
    const shown = box;
    if (typeof shown.showPopover === 'function' && !shown.matches(':popover-open')) {
      shown.showPopover();
    }
    position();
    helpOpened(close);
    const away = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!button?.contains(target) && !shown.contains(target)) close();
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      // Not also a shortcut, such as race control's pause.
      event.preventDefault();
      event.stopPropagation();
      const inside = shown.contains(document.activeElement);
      close();
      if (inside) button?.focus();
    };
    document.addEventListener('pointerdown', away);
    document.addEventListener('keydown', escape);
    window.addEventListener('scroll', position, true);
    window.addEventListener('resize', position);
    return () => {
      document.removeEventListener('pointerdown', away);
      document.removeEventListener('keydown', escape);
      window.removeEventListener('scroll', position, true);
      window.removeEventListener('resize', position);
      helpClosed(close);
      if (typeof shown.hidePopover === 'function' && shown.matches(':popover-open')) {
        shown.hidePopover();
      }
    };
  });

  $effect(() => () => clearTimeout(leaving));
</script>

<span class="help-tip">
  <button
    type="button"
    class="help-tip-button"
    bind:this={button}
    aria-label={topic ? t('help.about', { topic }) : t('help.label')}
    aria-expanded={open}
    aria-describedby="{id}-help"
    onclick={click}
    onfocus={focus}
    onfocusout={focusout}
    onpointerenter={pointerenter}
    onpointerleave={pointerleave}
  >
    <Info aria-hidden="true" />
  </button>
  <span
    id="{id}-help"
    class="help-tip-box"
    class:open
    role="tooltip"
    popover="manual"
    bind:this={box}
    onpointerenter={pointerenter}
    onpointerleave={pointerleave}
    onfocusout={focusout}
  >
    {#if children}{@render children()}{:else}{text}{/if}
  </span>
</span>
