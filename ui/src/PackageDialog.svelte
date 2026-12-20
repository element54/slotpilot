<script lang="ts">
  import { limits } from './lib/limits';
  // Asks where a theme, layout or certificate design being made or copied
  // goes, in the app's dialog (Modal.svelte): a new package, its name
  // prefilled with the part's, or a package made here already. Opened by
  // `choosePackage` in lib/packageChoice.ts.
  import type { PackageTarget } from './lib/api';
  import type { Translate } from './lib/i18n';
  import { packageTarget, type PackageChoice, type PackageOption } from './lib/packageChoice';
  import Modal from './Modal.svelte';

  let {
    t,
    name: partName,
    packages,
    onanswer,
  }: {
    t: Translate;
    /** The part's name, which a new package starts with. */
    name: string;
    /** The packages it can go into. */
    packages: readonly PackageOption[];
    /** The target chosen, `null` if cancelled. */
    onanswer: (target: PackageTarget | null) => void;
  } = $props();

  const id = $props.id();
  let field: HTMLInputElement;
  // What it starts with, once; then as chosen.
  // svelte-ignore state_referenced_locally
  let kind = $state<PackageChoice['kind']>('new');
  // svelte-ignore state_referenced_locally
  let name = $state(partName);
  // svelte-ignore state_referenced_locally
  let existing = $state(packages[0]?.id ?? '');

  const target = $derived(packageTarget(kind === 'new' ? { kind, name } : { kind, id: existing }));

  /** The name field, its text selected to type over. */
  function focusField() {
    field.focus();
    field.select();
    return field;
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (target !== null) onanswer(target);
  }
</script>

<Modal title={t('package_choice.title')} onclose={() => onanswer(null)} initialFocus={focusField}>
  <form class="form" onsubmit={submit}>
    <fieldset class="plain">
      <legend>{t('package_choice.question', { name: partName })}</legend>
      <label class="check">
        <input type="radio" name={`${id}-kind`} value="new" bind:group={kind} />
        {t('package_choice.new')}
      </label>
      <label class="indent">
        <span>{t('package_choice.name')}</span>
        <input
          bind:this={field}
          bind:value={name}
          maxlength={limits.extension_name_chars}
          disabled={kind !== 'new'}
          required={kind === 'new'}
        />
      </label>
      <label class="check">
        <input
          type="radio"
          name={`${id}-kind`}
          value="existing"
          bind:group={kind}
          disabled={packages.length === 0}
        />
        {t('package_choice.existing')}
      </label>
      {#if packages.length === 0}
        <p class="hint indent">{t('package_choice.none')}</p>
      {:else}
        <label class="indent">
          <span>{t('package_choice.package')}</span>
          <select bind:value={existing} disabled={kind !== 'existing'}>
            {#each packages as option (option.id)}
              <option value={option.id}>{option.name}</option>
            {/each}
          </select>
        </label>
      {/if}
    </fieldset>
    <div class="buttons">
      <button type="button" onclick={() => onanswer(null)}>{t('action.cancel')}</button>
      <button type="submit" class="primary" disabled={target === null}>
        {t('package_choice.confirm')}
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

  label:not(.check) {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .indent {
    margin-inline-start: 28px;
  }

  .hint {
    margin: 0;
  }
</style>
