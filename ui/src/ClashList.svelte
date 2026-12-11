<script lang="ts">
  // Asks what to do with imported items that exist already: skip or
  // replace, for each one or for all at once.
  import X from '@lucide/svelte/icons/x';
  import SkipForward from '@lucide/svelte/icons/skip-forward';
  import Replace from '@lucide/svelte/icons/replace';
  import Upload from '@lucide/svelte/icons/upload';
  import type { MessageKey, Params } from './lib/i18n';
  import type { ClashChoice } from './lib/transfer';

  interface Item {
    key: string;
    label: string;
    detail?: string;
  }

  interface Props {
    items: Item[];
    choices: Record<string, ClashChoice>;
    t: (key: MessageKey, params?: Params) => string;
    onconfirm: () => void;
    oncancel: () => void;
  }

  let { items, choices = $bindable(), t, onconfirm, oncancel }: Props = $props();

  function setAll(choice: ClashChoice) {
    choices = Object.fromEntries(items.map((item) => [item.key, choice]));
  }
</script>

<div class="clashes panel" role="group" aria-labelledby="clash-title">
  <h3 id="clash-title">{t('clash.title')}</h3>
  <p class="muted">{t('clash.hint')}</p>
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
      <li>
        <div class="what">
          <strong>{item.label}</strong>
          {#if item.detail}
            <span class="muted">{item.detail}</span>
          {/if}
        </div>
        <label>
          <input type="radio" value="skip" bind:group={choices[item.key]} />
          {t('clash.skip')}
        </label>
        <label>
          <input type="radio" value="replace" bind:group={choices[item.key]} />
          {t('clash.replace')}
        </label>
      </li>
    {/each}
  </ul>
  <div class="buttons">
    <button class="primary" type="button" onclick={onconfirm}><Upload />{t('clash.import')}</button>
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

  label {
    display: flex;
    align-items: center;
    gap: 6px;
  }
</style>
