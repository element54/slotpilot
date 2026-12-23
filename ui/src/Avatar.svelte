<script lang="ts">
  // A driver's round photo, or their short name in its place. 40 px wide,
  // or as `--avatar-size` says.
  let { driver }: { driver: { photo?: string | null; short_name: string } } = $props();
</script>

{#if driver.photo}
  <img class="avatar" src={driver.photo} alt="" />
{:else}
  <span class="avatar">{driver.short_name}</span>
{/if}

<style>
  .avatar {
    width: var(--avatar-size, 40px);
    height: var(--avatar-size, 40px);
    flex: none;
    border-radius: 50%;
    object-fit: cover;
    display: grid;
    place-items: center;
    font-size: var(--text-sm);
    font-weight: 700;
    background: var(--bg);
    border: 1px solid var(--border);
  }
</style>
