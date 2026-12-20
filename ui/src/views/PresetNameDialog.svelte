<script lang="ts">
  import { limits } from '../lib/limits';
  // Asks the name of a preset before saving or renaming it, in the app's
  // dialog (Modal.svelte). It stays open with the error if saving fails,
  // and closes once saved.
  import type { Translate } from '../lib/i18n';
  import Modal from '../Modal.svelte';

  let {
    t,
    title,
    name: initialName = '',
    onsave,
    onclose,
  }: {
    t: Translate;
    title: string;
    /** The name the field starts with. */
    name?: string;
    /** Saves under `name`; the error's text if that failed, else `null`. */
    onsave: (name: string) => Promise<string | null>;
    onclose: () => void;
  } = $props();

  let field: HTMLInputElement;
  // The name it starts with, once; then as typed.
  // svelte-ignore state_referenced_locally
  let name = $state(initialName);
  let error = $state<string | null>(null);
  let saving = $state(false);

  /** The field, its name selected to type over. */
  function focusField() {
    field.focus();
    field.select();
    return field;
  }

  const close = () => onclose();

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (name.trim() === '' || saving) return;
    saving = true;
    error = await onsave(name.trim());
    saving = false;
    if (error === null) close();
  }
</script>

<Modal {title} {onclose} initialFocus={focusField}>
  <form class="form" onsubmit={submit}>
    <label>
      <span>{t('view.preset_name')}</span>
      <input bind:this={field} bind:value={name} maxlength={limits.preset_name_chars} required />
    </label>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    <div class="buttons">
      <button type="button" onclick={close}>{t('action.cancel')}</button>
      <button type="submit" class="primary" disabled={name.trim() === '' || saving}>
        {t('action.save')}
      </button>
    </div>
  </form>
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .error {
    margin: 0;
  }
</style>
