<script lang="ts">
  // The views of the view chooser as tiles in the directory's groups
  // (`viewGroups`), each with a small sketch, its name (without what its
  // group already says) and a short note, as its entry names them. The
  // tiles are one group of radio buttons, so the arrow keys move the
  // choice; the chosen tile has the accent's border.
  import type { Translate } from '../lib/i18n';
  import { viewGroups } from '../lib/views/directory';
  import type { Design } from '../lib/views/route';
  import DesignPreview from './DesignPreview.svelte';

  let {
    t,
    legend,
    design = $bindable(),
  }: {
    t: Translate;
    /** The section's heading. */
    legend: string;
    design: Design;
  } = $props();

  const id = $props.id();
</script>

<fieldset class="designs">
  <legend>{legend}</legend>
  {#each viewGroups() as group (group.id)}
    <div class="group" role="group" aria-labelledby={`${id}-${group.id}`}>
      <span class="group-name" id={`${id}-${group.id}`}>{t(`view.design_group.${group.id}`)}</span>
      <div class="tiles">
        {#each group.entries as entry (entry.id)}
          {@const option = entry.id as Design}
          <label class="tile">
            <input
              class="visually-hidden"
              type="radio"
              name={`${id}-design`}
              value={option}
              bind:group={design}
            />
            <DesignPreview view={entry.id} />
            <span class="name">{t(entry.names.tile)}</span>
            <span class="note">{t(entry.names.note)}</span>
          </label>
        {/each}
      </div>
    </div>
  {/each}
</fieldset>

<style>
  .group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .group-name {
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 600;
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 10px;
  }

  .tile {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px;
    border: 2px solid var(--border);
    border-radius: 10px;
    background: var(--surface);
    cursor: pointer;
  }

  .tile:hover {
    border-color: var(--muted);
  }

  .tile:has(input:checked) {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 30%, transparent);
  }

  .tile:has(input:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .tile :global(.preview) {
    border-radius: 6px;
  }

  .name {
    font-size: var(--text-md);
    font-weight: 600;
    line-height: 1.25;
    overflow-wrap: break-word;
  }

  .note {
    color: var(--muted);
    font-size: var(--text-sm);
    line-height: 1.3;
  }
</style>
