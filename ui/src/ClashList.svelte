<script lang="ts">
  // Asks what to do with imported items that exist already: skip or
  // replace, for each one or for all at once. One that brings `options` of
  // its own is open: nothing is chosen for it until race control does.
  import X from '@lucide/svelte/icons/x';
  import SkipForward from '@lucide/svelte/icons/skip-forward';
  import Replace from '@lucide/svelte/icons/replace';
  import Upload from '@lucide/svelte/icons/upload';
  import type { MessageKey, Params } from './lib/i18n';
  import type { ClashChoice } from './lib/transfer';

  interface Option {
    value: ClashChoice;
    label: string;
    disabled?: boolean;
  }

  interface Item {
    key: string;
    label: string;
    detail?: string;
    /** What else than skip can be chosen, in place of replace. */
    options?: Option[];
  }

  interface Props {
    items: Item[];
    choices: Record<string, ClashChoice | undefined>;
    t: (key: MessageKey, params?: Params) => string;
    onconfirm: () => void;
    oncancel: () => void;
  }

  let { items, choices = $bindable(), t, onconfirm, oncancel }: Props = $props();

  const optionsOf = (item: Item): Option[] => [
    { value: 'skip', label: t('clash.skip') },
    ...(item.options ?? [{ value: 'replace' as const, label: t('clash.replace') }]),
  ];

  const open = $derived(items.filter((item) => item.options));
  const undecided = $derived(items.filter((item) => !choices[item.key]).length);

  /** Chooses `choice` for every item it fits: an open one is never
   * replaced without saying by whom. */
  function setAll(choice: 'skip' | 'replace') {
    const fitting = items.filter((item) => choice === 'skip' || !item.options);
    choices = {
      ...choices,
      ...Object.fromEntries(fitting.map((item) => [item.key, choice])),
    };
  }
</script>

<div class="clashes panel" role="group" aria-labelledby="clash-title">
  <h3 id="clash-title">{t('clash.title')}</h3>
  <p class="hint">{t('clash.hint')}</p>
  {#if open.length > 0}<p class="hint">{t('clash.open_hint')}</p>{/if}
  <div class="buttons">
    <button type="button" onclick={() => setAll('skip')}>
      <SkipForward />{t('clash.skip_all')}
    </button>
    <button type="button" onclick={() => setAll('replace')}>
      <Replace />{t('clash.replace_all')}
    </button>
  </div>
  <ul>
    {#each items as item (item.key)}
      <li class:open={item.options} role="group" aria-label={item.label}>
        <div class="what">
          <strong>{item.label}</strong>
          {#if item.detail}
            <span class="muted">{item.detail}</span>
          {/if}
        </div>
        {#each optionsOf(item) as option (option.value)}
          <label>
            <input
              type="radio"
              value={option.value}
              disabled={option.disabled}
              bind:group={choices[item.key]}
            />
            {option.label}
          </label>
        {/each}
      </li>
    {/each}
  </ul>
  {#if undecided > 0}
    <p class="warning" role="status">{t('clash.undecided', { count: undecided })}</p>
  {/if}
  <div class="buttons">
    <button class="primary" type="button" disabled={undecided > 0} onclick={onconfirm}>
      <Upload />{t('clash.import')}
    </button>
    <button type="button" onclick={oncancel}><X />{t('action.cancel')}</button>
  </div>
</div>

<style>
  .clashes {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-bottom: 16px;
  }

  h3,
  p {
    margin: 0;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  li {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 16px;
    padding: 8px 0;
    border-bottom: 1px solid var(--border);
  }

  .what {
    display: flex;
    flex-direction: column;
    flex: 1 1 200px;
  }

  /* An open one has long choices: each on a line of its own. */
  .open {
    flex-direction: column;
    align-items: stretch;
  }

  .open .what {
    flex: none;
  }

  .clashes label {
    display: flex;
    flex-direction: row;
    align-items: baseline;
    gap: 6px;
    color: inherit;
    font-weight: normal;
  }

  .clashes label:has(:disabled) {
    color: var(--muted);
  }
</style>
