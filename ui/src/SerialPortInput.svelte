<script lang="ts">
  // A serial port: typed in freely, or chosen from the ports the service
  // finds on its machine (USB ports first), listed afresh each time the
  // list opens. One look for every place a port is entered.
  import type { Api } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    value: string;
    /** The label shown above the field. */
    label: string;
    placeholder?: string;
    disabled?: boolean;
  }

  let { api, t, value = $bindable(), label, placeholder, disabled = false }: Props = $props();

  const id = $props.id();
  let open = $state(false);
  let ports = $state<string[] | null>(null);
  let failed = $state(false);
  let root = $state<HTMLElement | null>(null);

  async function load() {
    failed = false;
    try {
      ports = await api.serialPorts();
    } catch {
      ports = [];
      failed = true;
    }
  }

  function toggle() {
    open = !open;
    if (open) void load();
  }

  function choose(port: string) {
    value = port;
    open = false;
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'ArrowDown' && !open) {
      event.preventDefault();
      toggle();
    } else if (event.key === 'Escape' && open) {
      event.stopPropagation();
      open = false;
    }
  }

  // A click elsewhere closes the list.
  $effect(() => {
    if (!open) return;
    const close = (event: PointerEvent) => {
      if (root && !root.contains(event.target as Node)) open = false;
    };
    document.addEventListener('pointerdown', close);
    return () => document.removeEventListener('pointerdown', close);
  });
</script>

<div class="serial-port" bind:this={root}>
  <label for="{id}-input">{label}</label>
  <div class="field">
    <input
      id="{id}-input"
      bind:value
      {placeholder}
      {disabled}
      spellcheck="false"
      autocomplete="off"
      role="combobox"
      aria-expanded={open}
      aria-controls="{id}-list"
      {onkeydown}
    />
    <button
      type="button"
      class="icon-only"
      {disabled}
      title={t('serial_ports.show')}
      aria-label={t('serial_ports.show')}
      aria-expanded={open}
      aria-controls="{id}-list"
      onclick={toggle}
    >
      <ChevronDown />
    </button>
  </div>
  {#if open}
    <ul id="{id}-list" role="listbox" aria-label={label}>
      {#if ports === null}
        <li class="muted">{t('state.loading')}</li>
      {:else if ports.length === 0}
        <li class="muted">
          {failed ? t('serial_ports.failed') : t('connector_test.ports_none')}
        </li>
      {:else}
        {#each ports as port (port)}
          <li role="option" aria-selected={port === value}>
            <button type="button" class:chosen={port === value} onclick={() => choose(port)}>
              {port}
            </button>
          </li>
        {/each}
      {/if}
    </ul>
  {/if}
</div>

<style>
  .serial-port {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .field {
    display: flex;
    gap: 4px;
  }

  .field input {
    flex: 1;
    min-width: 0;
    font-family: var(--font-mono);
  }

  ul {
    position: absolute;
    top: 100%;
    left: 0;
    right: 0;
    z-index: 20;
    margin: 4px 0 0;
    padding: 4px;
    list-style: none;
    max-height: 240px;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface);
    box-shadow: 0 6px 20px rgb(0 0 0 / 18%);
  }

  li.muted {
    padding: 6px 10px;
  }

  li button {
    width: 100%;
    padding: 6px 10px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    font-family: var(--font-mono);
    text-align: left;
  }

  li button:hover,
  li button:focus-visible {
    background: var(--bg);
  }

  li button.chosen {
    font-weight: 700;
  }
</style>
