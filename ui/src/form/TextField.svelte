<script lang="ts">
  // A described text field: one line, at most `max_length` characters.
  import type { TextField } from '../lib/form/described';

  interface Props {
    field: TextField;
    id: string;
    placeholder: string;
    describedBy: string | undefined;
    invalid: boolean;
    value: string;
    ontouch: () => void;
  }

  let {
    field,
    id,
    placeholder,
    describedBy,
    invalid,
    value = $bindable(),
    ontouch,
  }: Props = $props();
</script>

<input
  {id}
  type="text"
  autocomplete="off"
  placeholder={placeholder || undefined}
  aria-required={field.required || undefined}
  aria-invalid={invalid || undefined}
  aria-describedby={describedBy}
  bind:value
  onblur={ontouch}
/>
