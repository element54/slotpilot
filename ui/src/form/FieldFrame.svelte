<script lang="ts">
  // The frame of a described field: its label above (on the field's main
  // control, `id`; a field of several controls is a group named by it),
  // the field, its help below as a hint and its problem as an error, which
  // the control names with `aria-describedby` (`describedBy`). A checkbox
  // (`check`) has its label after it on one line instead, as everywhere.
  import type { Snippet } from 'svelte';

  interface Props {
    id: string;
    label: string;
    help: string;
    problem: string | null;
    /** Several controls: a group named by the label instead of a label
     * on one control. */
    group?: boolean;
    /** A checkbox: the control first, its label after it. */
    check?: boolean;
    children: Snippet;
  }

  let { id, label, help, problem, group = false, check = false, children }: Props = $props();
</script>

{#if group}
  <div class="labelled" role="group" aria-labelledby="{id}-label">
    <span class="field-label" id="{id}-label">{label}</span>
    {@render children()}
    {@render below()}
  </div>
{:else if check}
  <div class="labelled">
    <label class="check" for={id}>
      {@render children()}
      <span>{label}</span>
    </label>
    {@render below()}
  </div>
{:else}
  <div class="labelled">
    <label for={id}>{label}</label>
    {@render children()}
    {@render below()}
  </div>
{/if}

{#snippet below()}
  {#if help}<p class="hint" id="{id}-help">{help}</p>{/if}
  {#if problem}<p class="error" id="{id}-problem" role="alert">{problem}</p>{/if}
{/snippet}

<style>
  /* As a field's label looks on a panel (app.css). */
  .field-label {
    color: var(--muted);
    font-size: var(--text-base);
    font-weight: 600;
  }

  .labelled > p {
    margin: 0;
  }
</style>
