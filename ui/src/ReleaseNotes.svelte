<script lang="ts">
  // Release notes from the internet (Markdown, lib/releaseNotes.ts) as
  // elements, never as HTML. Its headings go below those of the page.
  import { parseNotes, type Inline, type List } from './lib/releaseNotes';

  let { notes }: { notes: string } = $props();

  const blocks = $derived(parseNotes(notes));
</script>

{#snippet inline(parts: Inline[])}
  {#each parts as part, index (index)}
    {#if part.kind === 'text'}{part.text}{:else if part.kind === 'code'}<code>
        {part.text}
      </code>{:else if part.kind === 'strong'}<strong>
        {@render inline(part.content)}
      </strong>{:else if part.kind === 'em'}<em>{@render inline(part.content)}</em>{:else}<a
        href={part.href}
        target="_blank"
        rel="noreferrer"
      >
        {@render inline(part.content)}
      </a>{/if}
  {/each}
{/snippet}

{#snippet list({ ordered, items }: List)}
  <svelte:element this={ordered ? 'ol' : 'ul'}>
    {#each items as item, index (index)}
      <li>
        {@render inline(item.content)}
        {#each item.lists as inner, at (at)}{@render list(inner)}{/each}
      </li>
    {/each}
  </svelte:element>
{/snippet}

<div class="notes" lang="en">
  {#each blocks as block, index (index)}
    {#if block.kind === 'heading'}
      <svelte:element this={`h${Math.min(block.level + 1, 6)}`} class="notes-heading">
        {@render inline(block.content)}
      </svelte:element>
    {:else if block.kind === 'paragraph'}
      <p>{@render inline(block.content)}</p>
    {:else if block.kind === 'code'}
      <pre>{block.text}</pre>
    {:else}
      {@render list(block)}
    {/if}
  {/each}
</div>

<style>
  .notes {
    overflow-wrap: anywhere;
  }

  .notes > :global(*) {
    margin: 0 0 8px;
  }

  .notes > :global(:last-child) {
    margin-bottom: 0;
  }

  .notes > .notes-heading {
    margin: 16px 0 6px;
    font-size: 1rem;
  }

  .notes > .notes-heading:first-child {
    margin-top: 0;
  }

  .notes :global(:is(ul, ol)) {
    padding-left: 22px;
  }

  pre {
    white-space: pre-wrap;
  }
</style>
