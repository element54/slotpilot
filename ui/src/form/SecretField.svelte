<script lang="ts">
  // A described secret (a password or key): a password field that never
  // shows a stored value back; while one is stored it says so, and left
  // empty it keeps it (the form gives a secret back only once typed).
  import type { SecretField } from '../lib/form/described';
  import type { Translate } from '../lib/i18n';

  interface Props {
    t: Translate;
    field: SecretField;
    id: string;
    placeholder: string;
    describedBy: string | undefined;
    invalid: boolean;
    /** A value is stored. */
    stored: boolean;
    value: string;
    ontouch: () => void;
  }

  let {
    t,
    field,
    id,
    placeholder,
    describedBy,
    invalid,
    stored,
    value = $bindable(),
    ontouch,
  }: Props = $props();
</script>

<input
  {id}
  type="password"
  autocomplete="new-password"
  spellcheck="false"
  placeholder={stored ? t('form.secret_stored') : placeholder || undefined}
  aria-required={(field.required && !stored) || undefined}
  aria-invalid={invalid || undefined}
  aria-describedby={describedBy}
  bind:value
  onblur={ontouch}
/>
