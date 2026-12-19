<script lang="ts">
  // A described switch: a checkbox that reads as on or off, before its
  // label (FieldFrame with `check`).
  import type { SwitchField } from '../lib/form/described';

  interface Props {
    field: SwitchField;
    id: string;
    describedBy: string | undefined;
    invalid: boolean;
    value: boolean;
    ontouch: () => void;
  }

  let { id, describedBy, invalid, value = $bindable(), ontouch }: Props = $props();
</script>

<input
  {id}
  type="checkbox"
  role="switch"
  aria-invalid={invalid || undefined}
  aria-describedby={describedBy}
  bind:checked={value}
  onchange={ontouch}
/>
