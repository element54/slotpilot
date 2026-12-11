<script lang="ts" generics="T extends string">
  // A tab list and the panel of the chosen tab: one look and the same
  // keyboard use (arrows, Home, End) on every page.
  import type { Snippet } from 'svelte';
  import { tabAfterKey } from './lib/tabs';

  let {
    tabs,
    selected = $bindable(),
    label,
    id,
    children,
  }: {
    /** The tabs in order, each with its text. */
    tabs: readonly { id: T; label: string }[];
    selected: T;
    /** The accessible name of the tab list. */
    label: string;
    /** Prefix of the element ids, unique on the page. */
    id: string;
    children: Snippet;
  } = $props();

  function key(event: KeyboardEvent) {
    const next = tabAfterKey(
      tabs.map((tab) => tab.id),
      selected,
      event.key,
    );
    if (next === null) return;
    event.preventDefault();
    selected = next;
    document.getElementById(`${id}-tab-${next}`)?.focus();
  }
</script>

<div class="tabs" role="tablist" aria-label={label} tabindex="-1" onkeydown={key}>
  {#each tabs as tab (tab.id)}
    <button
      type="button"
      role="tab"
      id={`${id}-tab-${tab.id}`}
      aria-selected={selected === tab.id}
      aria-controls={`${id}-tab-panel`}
      tabindex={selected === tab.id ? 0 : -1}
      onclick={() => (selected = tab.id)}
    >
      {tab.label}
    </button>
  {/each}
</div>
<div
  class="tab-panel"
  id={`${id}-tab-panel`}
  role="tabpanel"
  aria-labelledby={`${id}-tab-${selected}`}
>
  {@render children()}
</div>

<style>
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    border-bottom: 1px solid var(--border);
  }

  .tabs button {
    margin-bottom: -1px;
    border: 1px solid transparent;
    border-radius: 6px 6px 0 0;
    background: none;
    color: var(--muted);
  }

  .tabs button[aria-selected='true'] {
    border-color: var(--border);
    border-bottom-color: var(--bg);
    background: var(--bg);
    color: var(--fg);
    font-weight: 600;
  }

  .tab-panel {
    min-width: 0;
  }
</style>
