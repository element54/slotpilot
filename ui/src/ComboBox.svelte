<script lang="ts">
  // A combo box: a text field typed in freely, or filled from a list the
  // chevron (or ArrowDown) opens. The list floats over the page, so the
  // scrolling frame of a table does not clip it. One look and behaviour
  // for every such field (`.combo*` in app.css). With `pick` it takes only
  // the entries of its list (see PickBox.svelte). Its text is monospace,
  // for codes (pins, ports, uids, addresses, scales); `prose` gives names
  // and free text the page's own font, as `pick` does.
  import { untrack } from 'svelte';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import UserPlus from '@lucide/svelte/icons/user-plus';
  import {
    activeAfterKey,
    firstPickable,
    listPlace,
    type ComboAction,
    type ComboOption,
  } from './lib/combo';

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
    /** Whether what was typed is wrong (marked like any invalid field). */
    invalid?: boolean;
    /** The id of a text describing the field, e.g. what is wrong with it. */
    describedBy?: string;
    /** Names or free text, not codes: the page's own font instead of
     * monospace (always so with `pick`). */
    prose?: boolean;
    /** `false`: a plain field, no list and no chevron. */
    hasList?: boolean;
    /** Whether typing opens the list, narrowed to what was typed. */
    filters?: boolean;
    /** Called when the list opens. */
    onopen?: () => void;
    /** An entry heading the list that runs something, e.g. a search. */
    action?: ComboAction;
    /** Called when the field is left or an entry picked. */
    onchange?: () => void;
    /** Called with the entry picked, before `onchange`. */
    onpick?: (option: ComboOption) => void;
    /** Known values only: picking an entry calls this (then `onpick`)
     * instead of putting its value into the field and calling `onchange`,
     * and typing makes the first match active, so Enter picks it. */
    pick?: (option: ComboOption) => void;
    /** The value of the entry marked as chosen (default: `value`). */
    chosen?: string;
    /** Called when focus leaves the combo box (`leave`) or Escape is
     * pressed with the list closed (`escape`): the place to drop text that
     * names no entry. */
    onsettle?: (how: 'leave' | 'escape') => void;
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
    invalid = false,
    describedBy,
    prose = false,
    hasList = true,
    filters = false,
    onopen,
    action,
    onchange,
    onpick,
    pick,
    chosen,
    onsettle,
  }: Props = $props();

  let open = $state(false);
  let query = $state('');
  let active = $state(-1);
  let root = $state<HTMLElement | null>(null);
  let field = $state<HTMLElement | null>(null);
  let place = $state<ReturnType<typeof listPlace> | null>(null);

  /** The entries listed. Known values stay as they were when the list
   * opened or the text changed: entries in a live order (standings) must not
   * move under the pointer or the active entry. */
  const shown = $derived.by(() => {
    if (!open) return null;
    const typed = query;
    return pick ? untrack(() => options(typed)) : options(typed);
  });
  const listId = $derived(`${id}-list`);
  const optionId = (index: number) => `${id}-option-${index}`;
  /** Entries before the options: the action, if any. */
  const lead = $derived(action ? 1 : 0);
  const count = $derived(lead + (shown?.length ?? 0));
  const marked = $derived(chosen ?? value);
  /** Whether a group heading goes before option `index`. */
  const headed = (index: number) =>
    !!shown?.[index].group && shown[index].group !== shown[index - 1]?.group;
  /** Whether the entry at `index` (the action first) cannot be picked. */
  const unpickable = (index: number) =>
    index < lead ? Boolean(action?.disabled) : Boolean(shown?.[index - lead]?.disabled);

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
    if (option.disabled) return;
    close();
    if (pick) {
      pick(option);
      onpick?.(option);
      return;
    }
    value = option.value;
    onpick?.(option);
    onchange?.();
  }

  /** Picks the entry at `index` (the action first, then the options). */
  function pickAt(index: number) {
    if (action && index === 0) {
      if (!action.disabled) action.run();
      return;
    }
    const option = shown?.[index - lead];
    if (option) choose(option);
  }

  function oninput() {
    if (!filters || !hasList) return;
    show();
    query = value;
    if (!pick) {
      active = -1;
      return;
    }
    const first = firstPickable(options(query) ?? []);
    active = first < 0 ? -1 : lead + first;
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      if (!hasList) return;
      event.preventDefault();
      if (!open) {
        show();
        return;
      }
      active = activeAfterKey(active, count, event.key, unpickable);
    } else if (event.key === 'Enter' && open && active >= 0 && active < count) {
      event.preventDefault();
      pickAt(active);
    } else if (event.key === 'Enter' && pick) {
      // As in a <select>, Enter submits no form: text not yet taken would
      // send it with the former choice.
      event.preventDefault();
    } else if (event.key === 'Escape' && open) {
      // Not also the dialog around it.
      event.preventDefault();
      event.stopPropagation();
      close();
    } else if (event.key === 'Escape' && onsettle) {
      onsettle('escape');
    }
  }

  function onfocusout(event: FocusEvent) {
    if (root && !root.contains(event.relatedTarget as Node | null)) {
      close();
      onsettle?.('leave');
    }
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

<div class="combo" class:prose={prose || pick !== undefined} bind:this={root} {onfocusout}>
  <div class="combo-field" bind:this={field}>
    <input
      {id}
      bind:value
      {placeholder}
      {disabled}
      title={pick && value ? value : undefined}
      aria-label={ariaLabel}
      aria-invalid={invalid || undefined}
      aria-describedby={describedBy}
      spellcheck="false"
      autocomplete="off"
      role="combobox"
      aria-autocomplete={filters ? 'list' : 'none'}
      aria-expanded={open}
      aria-controls={hasList ? listId : undefined}
      aria-activedescendant={open && active >= 0 ? optionId(active) : undefined}
      {oninput}
      {onkeydown}
      onchange={pick ? undefined : onchange}
      onfocus={pick ? (event) => event.currentTarget.select() : undefined}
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
      style:max-width="calc(100vw - {place.left}px - 8px)"
      style:top={place.top === null ? null : `${place.top}px`}
      style:bottom={place.bottom === null ? null : `${place.bottom}px`}
    >
      <!-- Keys stay in the input, which moves the active entry
           (aria-activedescendant); a click picks one. -->
      {#if action}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id={optionId(0)}
          role="option"
          aria-selected="false"
          aria-disabled={action.disabled ? 'true' : undefined}
          class="combo-action"
          class:active={active === 0}
          onpointerdown={(event) => event.preventDefault()}
          onclick={() => pickAt(0)}
        >
          {action.text}
        </li>
      {/if}
      {#if !shown || shown.length === 0}
        {#if note}
          <li class="combo-note muted">{note}</li>
        {/if}
      {:else}
        {#each shown as option, index (option.value)}
          {#if headed(index)}
            <li class="combo-group" role="presentation">{option.group}</li>
          {/if}
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <li
            id={optionId(lead + index)}
            role="option"
            aria-selected={option.value === marked}
            aria-disabled={option.disabled || undefined}
            class:active={lead + index === active}
            class:chosen={option.value === marked}
            class:disabled={option.disabled}
            class:creates={option.creates}
            onpointerdown={(event) => event.preventDefault()}
            onclick={() => choose(option)}
          >
            {#if option.creates}<UserPlus aria-hidden="true" />{/if}
            {option.text}
            {#if option.detail}
              <span class="combo-detail">{option.detail}</span>
            {/if}
          </li>
        {/each}
      {/if}
    </ul>
  {/if}
</div>
