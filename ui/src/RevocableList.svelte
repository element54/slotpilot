<script lang="ts">
  // Penalties or corrections given, each with who, what and when, and a
  // button to take one back where that is allowed.
  import Undo2 from '@lucide/svelte/icons/undo-2';

  let {
    items,
    revokeLabel,
    onrevoke,
  }: {
    items: readonly {
      id: number;
      who: string;
      what: string;
      meta: string;
      /** Taken back: struck through. */
      struck: boolean;
      revocable: boolean;
    }[];
    revokeLabel: string;
    onrevoke: (id: number) => void;
  } = $props();
</script>

{#if items.length > 0}
  <div class="table-frame compact">
    <table>
      <tbody>
        {#each items as item (item.id)}
          <tr class:struck={item.struck}>
            <td class="who">{item.who}</td>
            <td class="what">{item.what}</td>
            <td class="muted">{item.meta}</td>
            <td class="no-print">
              {#if item.revocable}
                <div class="row-actions">
                  <button type="button" onclick={() => onrevoke(item.id)}>
                    <Undo2 />{revokeLabel}
                  </button>
                </div>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}

<style>
  .who {
    font-weight: 700;
  }

  .struck .what {
    text-decoration: line-through;
    color: var(--muted);
  }
</style>
