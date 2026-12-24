<script lang="ts" generics="T extends string">
  // The steps of something done one after the other, over its content: the
  // one shown stands out, those done have a tick, and each that can be
  // opened is a button. On a narrow screen only the step shown is named.
  import Check from '@lucide/svelte/icons/check';

  let {
    steps,
    current,
    label,
    onopen,
  }: {
    /** In order, each with its name and whether it can be opened now. */
    steps: readonly { id: T; label: string; open: boolean }[];
    current: T;
    /** The accessible name of the steps. */
    label: string;
    onopen: (step: T) => void;
  } = $props();

  const at = $derived(steps.findIndex((step) => step.id === current));
</script>

<nav aria-label={label}>
  <ol class="steps">
    {#each steps as step, index (step.id)}
      <li class:current={index === at} class:done={index < at}>
        <button
          type="button"
          aria-current={index === at ? 'step' : undefined}
          disabled={!step.open && index !== at}
          onclick={() => index !== at && onopen(step.id)}
        >
          <span class="mark" aria-hidden="true">
            {#if index < at}<Check />{:else}{index + 1}{/if}
          </span>
          <span class="name">{step.label}</span>
        </button>
      </li>
    {/each}
  </ol>
</nav>

<style>
  .steps {
    display: flex;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex: 0 1 auto;
    align-items: center;
    min-width: 0;
  }

  li + li::before {
    content: '';
    flex: none;
    width: 16px;
    border-top: 2px solid var(--border);
  }

  button {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 6px 8px;
    border: none;
    background: none;
    color: var(--muted);
  }

  .current button {
    color: var(--fg);
    font-weight: 700;
    cursor: default;
  }

  .mark {
    display: grid;
    flex: none;
    place-items: center;
    box-sizing: border-box;
    width: 28px;
    height: 28px;
    border: 2px solid var(--border);
    border-radius: 50%;
    font-size: var(--text-md);
    font-weight: 700;
  }

  .mark :global(svg.lucide) {
    margin: 0;
    vertical-align: 0;
  }

  .current .mark {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-fg);
  }

  .done .mark {
    border-color: var(--accent);
    color: var(--accent);
  }

  @media (max-width: 760px) {
    li:not(.current) .name {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
      white-space: nowrap;
    }

    li:not(.current) button {
      position: relative;
      padding-inline: 2px;
    }

    li + li::before {
      width: 6px;
    }
  }
</style>
