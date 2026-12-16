<script lang="ts">
  // Asks the name of a preset before saving or renaming it, in the app's
  // dialog look (`dialog.modal`, as ConfirmDialog.svelte). It stays open
  // with the error if saving fails, and closes once saved.
  import type { Translate } from '../lib/i18n';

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

  const id = $props.id();
  let dialog: HTMLDialogElement;
  let field: HTMLInputElement;
  let name = $state('');
  let error = $state<string | null>(null);
  let saving = $state(false);
  const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;

  $effect(() => {
    name = initialName;
    dialog.showModal();
    field.focus();
    field.select();
  });

  function close() {
    dialog.close();
    before?.focus();
    onclose();
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (name.trim() === '' || saving) return;
    saving = true;
    error = await onsave(name.trim());
    saving = false;
    if (error === null) close();
  }
</script>

<!-- Keys stay in the dialog: Escape cancels it and is no pause shortcut. -->
<dialog
  bind:this={dialog}
  class="modal"
  aria-labelledby={`${id}-title`}
  oncancel={(event) => {
    event.preventDefault();
    close();
  }}
  onkeydown={(event) => event.stopPropagation()}
>
  <form class="form" onsubmit={submit}>
    <h3 id={`${id}-title`}>{title}</h3>
    <label>
      <span>{t('view.preset_name')}</span>
      <input bind:this={field} bind:value={name} maxlength="60" required />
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
</dialog>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  h3 {
    margin: 0;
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
