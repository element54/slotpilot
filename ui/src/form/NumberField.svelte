<script lang="ts">
  // A described number: within `min` and `max`, in `step`s, its unit
  // after it. Empty is `null`; what is no number is NaN, which the form
  // marks.
  import type { NumberField } from '../lib/form/described';

  interface Props {
    field: NumberField;
    id: string;
    placeholder: string;
    unit: string;
    describedBy: string | undefined;
    invalid: boolean;
    value: number | null;
    ontouch: () => void;
  }

  let {
    field,
    id,
    placeholder,
    unit,
    describedBy,
    invalid,
    value = $bindable(),
    ontouch,
  }: Props = $props();

  function read(input: HTMLInputElement) {
    if (input.value === '') value = input.validity.badInput ? Number.NaN : null;
    else value = input.valueAsNumber;
  }
</script>

<span class="number-field">
  <input
    {id}
    type="number"
    min={field.min}
    max={field.max}
    step={field.step ?? 'any'}
    placeholder={placeholder || undefined}
    aria-required={field.required || undefined}
    aria-invalid={invalid || undefined}
    aria-describedby={describedBy}
    value={value === null || Number.isNaN(value) ? '' : value}
    oninput={(event) => read(event.currentTarget)}
    onblur={ontouch}
  />
  {#if unit}<span class="muted">{unit}</span>{/if}
</span>

<style>
  .number-field {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .number-field input {
    flex: 1;
    min-width: 0;
  }
</style>
