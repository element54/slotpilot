<script lang="ts">
  // A described choice: a select of its options, with an empty choice
  // first while nothing is chosen or the field may stay empty.
  import { textIn, type ChoiceField } from '../lib/form/described';
  import type { Translate } from '../lib/i18n';

  interface Props {
    t: Translate;
    language: string;
    field: ChoiceField;
    id: string;
    placeholder: string;
    describedBy: string | undefined;
    invalid: boolean;
    value: string;
    ontouch: () => void;
  }

  let {
    t,
    language,
    field,
    id,
    placeholder,
    describedBy,
    invalid,
    value = $bindable(),
    ontouch,
  }: Props = $props();

  const empty = $derived(
    placeholder
      ? t('form.default_is', { value: placeholder })
      : field.required
        ? t('form.choose')
        : t('form.none'),
  );
</script>

<select
  {id}
  aria-required={field.required || undefined}
  aria-invalid={invalid || undefined}
  aria-describedby={describedBy}
  bind:value
  onchange={ontouch}
>
  {#if value === '' || !field.required}<option value="">{empty}</option>{/if}
  {#each field.options as option (option.value)}
    <option value={option.value}>{textIn(option.label, language)}</option>
  {/each}
</select>
