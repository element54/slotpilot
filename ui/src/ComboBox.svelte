<script lang="ts">
  // A combo box: a text field typed in freely, or filled from a list the
  // chevron (or ArrowDown) opens. The list floats over the page, so the
  // scrolling frame of a table does not clip it. One look and behaviour
  // for every such field (`.combo*` in app.css).
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import { activeAfterKey, listPlace, type ComboOption } from './lib/combo';

  interface Props {
    value: string;
    /** The input's id; the list's and entries' ids are made from it. */
    id: string;
    /** The entries to show; `query` is what was typed since the list
     * opened (empty: show them all); `null` while they are loading. */
    options: (query: string) => ComboOption[] | null;
    /** A line shown in the list while it has no entries (loading, none
     * found, failed). */
    note?: string;
    /** The name of the list, and the chevron's tooltip. */
    listLabel: string;
    buttonLabel: string;
    /** The input's name for screen readers, when no `<label>` names it. */
    ariaLabel?: string;
    placeholder?: string;
    disabled?: boolean;
    /** `false`: a plain field, no list and no chevron. */
    hasList?: boolean;
    /** Whether typing opens the list, narrowed to what was typed. */
    filters?: boolean;
    /** Called when the list opens. */
    onopen?: () => void;
    /** Called when the field is left or an entry picked. */
    onchange?: () => void;
  }

  let {
    value = $bindable(),
    id,
    options,
    note,
    listLabel,
    buttonLabel,
    ariaLabel,
    placeholder,
    disabled = false,
    hasList = true,
    filters = false,
    onopen,
    onchange,
  }: Props = $props();

  let open = $state(false);
  let query = $state('');
  let active = $state(-1);
  let root = $state<HTMLElement | null>(null);
  let field = $state<HTMLElement | null>(null);
  let place = $state<ReturnType<typeof listPlace> | null>(null);

  const shown = $derived(open ? options(query) : null);
  const listId = $derived(`${id}-list`);
  const optionId = (index: number) => `${id}-option-${index}`;

  function show() {
    if (open || !hasList || disabled) return;
    query = '';
    active = -1;
    open = true;
    onopen?.();
  }

  function close() {
    open = false;
    active = -1;
  }

  function toggle() {
    if (open) close();
    else show();
  }

  function choose(option: ComboOption) {
    value = option.value;
    close();
    onchange?.();
  }

  function oninput() {
    if (!filters || !hasList) return;
    show();
    query = value;
    active = -1;
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      if (!hasList) return;
      event.preventDefault();
      if (!open) {
        show();
        return;
      }
      active = activeAfterKey(active, shown?.length ?? 0, event.key);
    } else if (event.key === 'Enter' && open && shown && shown[active]) {
      event.preventDefault();
      choose(shown[active]);
    } else if (event.key === 'Escape' && open) {
      event.stopPropagation();
      close();
    }
  }

  function onfocusout(event: FocusEvent) {
    if (root && !root.contains(event.relatedTarget as Node | null)) close();
  }

  function position() {
    if (!field) return;
    place = listPlace(field.getBoundingClientRect(), window.innerHeight);
  }

  // The list follows the field while the page scrolls or the window
  // changes size; a click elsewhere closes it.
  $effect(() => {
    if (!open) return;
    position();
    const away = (event: PointerEvent) => {
      if (root && !root.contains(event.target as Node)) close();
    };
    document.addEventListener('pointerdown', away);
    window.addEventListener('scroll', position, true);
    window.addEventListener('resize', position);
    return () => {
      document.removeEventListener('pointerdown', away);
      window.removeEventListener('scroll', position, true);
      window.removeEventListener('resize', position);
    };
  });

  // The active entry stays in view.
  $effect(() => {
    if (active < 0) return;
    document.getElementById(optionId(active))?.scrollIntoView({ block: 'nearest' });
  });
</script>

<div class="combo" bind:this={root} {onfocusout}>
  <div class="combo-field" bind:this={field}>
    <input
      {id}
      bind:value
      {placeholder}
      {disabled}
      aria-label={ariaLabel}
      spellcheck="false"
      autocomplete="off"
      role="combobox"
      aria-autocomplete={filters ? 'list' : 'none'}
      aria-expanded={open}
      aria-controls={hasList ? listId : undefined}
      aria-activedescendant={open && active >= 0 ? optionId(active) : undefined}
      {oninput}
      {onkeydown}
      {onchange}
    />
    {#if hasList}
      <button
        type="button"
        class="icon-only"
        tabindex="-1"
        {disabled}
        title={buttonLabel}
        aria-label={buttonLabel}
        aria-expanded={open}
        aria-controls={listId}
        onclick={toggle}
      >
        <ChevronDown />
      </button>
    {/if}
  </div>
  {#if open && place}
    <ul
      id={listId}
      class="combo-list"
      role="listbox"
      aria-label={listLabel}
      style:left="{place.left}px"
      style:min-width="{place.minWidth}px"
      style:top={place.top === null ? null : `${place.top}px`}
      style:bottom={place.bottom === null ? null : `${place.bottom}px`}
    >
      {#if !shown || shown.length === 0}
        {#if note}
          <li class="combo-note muted">{note}</li>
        {/if}
      {:else}
        {#each shown as option, index (option.value)}
          <!-- Keys stay in the input, which moves the active entry
               (aria-activedescendant); a click picks one. -->
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <li
            id={optionId(index)}
            role="option"
            aria-selected={option.value === value}
            class:active={index === active}
            class:chosen={option.value === value}
            onpointerdown={(event) => event.preventDefault()}
            onclick={() => choose(option)}
          >
            {option.text}
          </li>
        {/each}
      {/if}
    </ul>
  {/if}
</div>
