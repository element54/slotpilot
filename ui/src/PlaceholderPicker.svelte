<script lang="ts">
  // A list to insert a placeholder into a text from (lib/placeholders.ts),
  // below the text's field: it reads `label` until one is chosen, hands
  // the placeholder as written to `onpick` and reads `label` again. The
  // layout editor offers it below the texts of the block `text`.
  import type { PlaceholderChoice } from './lib/blocks/textPlaceholders';

  let {
    label,
    groups,
    onpick,
  }: {
    label: string;
    /** The placeholders in groups, each with its label. */
    groups: readonly { label: string; options: readonly PlaceholderChoice[] }[];
    onpick: (placeholder: string) => void;
  } = $props();

  function picked(event: Event & { currentTarget: HTMLSelectElement }) {
    const select = event.currentTarget;
    if (select.value !== '') onpick(select.value);
    select.value = '';
  }
</script>

<select class="placeholder-picker" aria-label={label} onchange={picked}>
  <option value="">{label}</option>
  {#each groups as group (group.label)}
    <optgroup label={group.label}>
      {#each group.options as option (option.value)}
        <option value={option.value}>{option.label}</option>
      {/each}
    </optgroup>
  {/each}
</select>

<style>
  .placeholder-picker {
    margin-top: 0.35rem;
    max-width: 100%;
  }
</style>
