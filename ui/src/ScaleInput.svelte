<script lang="ts">
  // A scale typed as the denominator after a fixed "1:", with the common
  // scales offered; empty means none.
  import { COMMON_SCALES, MAX_SCALE, MIN_SCALE } from './lib/scale';

  let {
    value = $bindable(),
    placeholder = '',
    id,
  }: { value: number | null; placeholder?: string; id: string } = $props();
</script>

<span class="scale">
  <span class="prefix" aria-hidden="true">1:</span>
  <input
    {id}
    type="number"
    min={MIN_SCALE}
    max={MAX_SCALE}
    step="1"
    list="{id}-common"
    value={value ?? ''}
    {placeholder}
    oninput={(e) =>
      (value = Number.isNaN(e.currentTarget.valueAsNumber) ? null : e.currentTarget.valueAsNumber)}
  />
  <datalist id="{id}-common">
    {#each COMMON_SCALES as scale (scale)}
      <option value={scale}></option>
    {/each}
  </datalist>
</span>

<style>
  .scale {
    display: flex;
    align-items: center;
    gap: 0.25rem;
  }

  .prefix {
    color: var(--muted);
  }

  input {
    flex: 1;
    min-width: 0;
  }
</style>
