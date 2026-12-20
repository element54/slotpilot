<script lang="ts">
  // A form made from a description (lib/form/described.ts): each field
  // with its label and help in the UI's language (else English, else any)
  // and one component per kind (form/), groups as fieldsets. The values
  // are the caller's (`formValues`, given back with `formResult`); a
  // field's problem shows once it was left or changed, or for all with
  // `showProblems` (after Save was tried). The caller asks `formProblems`
  // whether it may save. Problems found elsewhere (`errors`, e.g. a
  // refusal of the service) show at their field over its own; `extra`
  // adds something below a field (e.g. a button that fills it), given the
  // field and the id of its control.
  import type { Snippet } from 'svelte';
  import ChoiceField from './form/ChoiceField.svelte';
  import ColorField from './form/ColorField.svelte';
  import FieldFrame from './form/FieldFrame.svelte';
  import FontField from './form/FontField.svelte';
  import ImageField from './form/ImageField.svelte';
  import NumberField from './form/NumberField.svelte';
  import SecretField from './form/SecretField.svelte';
  import SwitchField from './form/SwitchField.svelte';
  import TextField from './form/TextField.svelte';
  import {
    formProblems,
    problemText,
    textIn,
    type DescribedField,
    type FileValue,
    type FontValue,
    type FormDescription,
    type FormValues,
  } from './lib/form/described';
  import type { Translate } from './lib/i18n';

  interface Props {
    t: Translate;
    language: string;
    description: FormDescription;
    /** What the fields hold, changed as they are edited. */
    values: FormValues;
    /** The secrets with a value stored (`secretsStored`). */
    stored?: readonly string[];
    /** Show every field's problem, not only those of fields touched. */
    showProblems?: boolean;
    /** Problems found elsewhere by key, each shown at its field. */
    errors?: Readonly<Record<string, string>>;
    /** More below a field's control, given the field and the control's id. */
    extra?: Snippet<[DescribedField, string]>;
  }

  let {
    t,
    language,
    description,
    values = $bindable(),
    stored = [],
    showProblems = false,
    errors = {},
    extra,
  }: Props = $props();

  const uid = $props.id();
  let touched = $state<Record<string, boolean>>({});
  const problems = $derived(formProblems(description, values, stored));

  /** The problem's text a field shows, `null` while it shows none. */
  function shownProblem(key: string): string | null {
    if (errors[key] !== undefined) return errors[key];
    const problem = problems[key];
    return problem && (showProblems || touched[key]) ? problemText(t, language, problem) : null;
  }

  /** Binds a field's value as the kind it is. */
  function bound<T>(key: string) {
    return {
      get: () => values[key] as T,
      set: (value: T) => {
        values[key] = value as FormValues[string];
      },
    };
  }
</script>

{#snippet described(field: DescribedField)}
  {@const id = `${uid}-${field.key}`}
  {@const help = textIn(field.help, language)}
  {@const problem = shownProblem(field.key)}
  {@const describedBy =
    [help && `${id}-help`, problem && `${id}-problem`].filter(Boolean).join(' ') || undefined}
  {@const placeholder = textIn(field.placeholder, language)}
  {@const invalid = problem !== null}
  {@const ontouch = () => (touched[field.key] = true)}
  <FieldFrame
    {id}
    label={textIn(field.label, language)}
    {help}
    {problem}
    group={field.type === 'image'}
    check={field.type === 'switch'}
  >
    {#if field.type === 'text'}
      {@const value = bound<string>(field.key)}
      <TextField
        {field}
        {id}
        {placeholder}
        {describedBy}
        {invalid}
        bind:value={value.get, value.set}
        {ontouch}
      />
    {:else if field.type === 'secret'}
      {@const value = bound<string>(field.key)}
      <SecretField
        {t}
        {field}
        {id}
        {placeholder}
        {describedBy}
        {invalid}
        stored={stored.includes(field.key)}
        bind:value={value.get, value.set}
        {ontouch}
      />
    {:else if field.type === 'number'}
      {@const value = bound<number | null>(field.key)}
      <NumberField
        {field}
        {id}
        {placeholder}
        unit={textIn(field.unit, language)}
        {describedBy}
        {invalid}
        bind:value={value.get, value.set}
        {ontouch}
      />
    {:else if field.type === 'choice'}
      {@const value = bound<string>(field.key)}
      <ChoiceField
        {t}
        {language}
        {field}
        {id}
        {placeholder}
        {describedBy}
        {invalid}
        bind:value={value.get, value.set}
        {ontouch}
      />
    {:else if field.type === 'color'}
      {@const value = bound<string>(field.key)}
      <ColorField
        {t}
        {language}
        {field}
        {id}
        {placeholder}
        {describedBy}
        {invalid}
        bind:value={value.get, value.set}
        {ontouch}
      />
    {:else if field.type === 'font'}
      {@const value = bound<FontValue | null>(field.key)}
      <FontField
        {t}
        {language}
        {field}
        {id}
        {placeholder}
        {describedBy}
        {invalid}
        bind:value={value.get, value.set}
        {ontouch}
      />
    {:else if field.type === 'switch'}
      {@const value = bound<boolean>(field.key)}
      <SwitchField
        {field}
        {id}
        {describedBy}
        {invalid}
        bind:value={value.get, value.set}
        {ontouch}
      />
    {:else if field.type === 'image'}
      {@const value = bound<FileValue>(field.key)}
      <ImageField
        {t}
        {language}
        {field}
        {placeholder}
        bind:value={value.get, value.set}
        {ontouch}
      />
    {/if}
    {@render extra?.(field, id)}
  </FieldFrame>
{/snippet}

<div class="form described-form">
  {#each description as entry (entry.key)}
    {#if entry.type === 'group'}
      <fieldset>
        <legend>{textIn(entry.label, language)}</legend>
        {#if entry.help}<p class="hint">{textIn(entry.help, language)}</p>{/if}
        {#each entry.fields as field (field.key)}
          {@render described(field)}
        {/each}
      </fieldset>
    {:else}
      {@render described(entry)}
    {/if}
  {/each}
</div>
