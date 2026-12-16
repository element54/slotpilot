<script lang="ts">
  // A link or secret to copy: a read-only field that selects its text when
  // focused, and a button that puts it on the clipboard and says "Copied"
  // for a moment (lib/copy.ts). Without a clipboard (plain http on the LAN)
  // the button selects the text, so that it can be copied by hand.
  import Copy from '@lucide/svelte/icons/copy';
  import CopyCheck from '@lucide/svelte/icons/copy-check';
  import { copiedFeedback, copyText } from './lib/copy';
  import type { Translate } from './lib/i18n';

  let {
    t,
    value,
    label,
    showLabel = false,
    disabled = false,
  }: {
    t: Translate;
    /** What is copied. */
    value: string;
    /** The field's name, e.g. "Link"; read aloud unless `showLabel`. */
    label: string;
    /** Shows `label` above the field. */
    showLabel?: boolean;
    /** Nothing to copy yet. */
    disabled?: boolean;
  } = $props();

  let copied = $state(false);
  let field: HTMLInputElement | undefined = $state();
  const feedback = copiedFeedback((on) => (copied = on));

  $effect(() => feedback.cancel);

  async function copy() {
    if (await copyText(value)) {
      feedback.copied();
    } else {
      field?.focus();
      field?.select();
    }
  }
</script>

<div class="copy-field">
  {#if showLabel}
    <label class="copy-field-label">
      <span>{label}</span>
      {@render input()}
    </label>
  {:else}
    {@render input()}
  {/if}
  <button type="button" onclick={copy} {disabled}>
    {#if copied}<CopyCheck />{t('copy.copied')}{:else}<Copy />{t('copy.copy')}{/if}
  </button>
</div>

{#snippet input()}
  <input
    bind:this={field}
    readonly
    {value}
    aria-label={showLabel ? undefined : label}
    onfocus={(event) => event.currentTarget.select()}
  />
{/snippet}

<style>
  /* The button goes below the field where both do not fit on a line. */
  .copy-field {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 6px;
  }

  .copy-field-label {
    flex: 1 1 12rem;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--text-sm);
  }

  .copy-field > input {
    flex: 1 1 12rem;
  }

  input {
    min-width: 0;
    font-family: var(--font-mono);
    font-size: var(--text-sm);
  }

  button {
    flex: none;
    white-space: nowrap;
  }
</style>
