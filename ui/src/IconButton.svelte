<script lang="ts">
  // A small button that shows only its icon, e.g. in a table row; the
  // label is its accessible name and tooltip. As `submit` it sends the form
  // it is in, `primary` marks the one thing to do there. While `busy` it shows a
  // turning circle instead, e.g. until a device has answered.
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import type { LucideIcon } from './lib/icons';

  let {
    icon: Icon,
    label,
    onclick,
    disabled = false,
    busy = false,
    submit = false,
    primary = false,
  }: {
    icon: LucideIcon;
    label: string;
    onclick?: () => void;
    disabled?: boolean;
    busy?: boolean;
    submit?: boolean;
    primary?: boolean;
  } = $props();
</script>

<button
  type={submit ? 'submit' : 'button'}
  class="icon-only"
  class:primary
  class:busy
  title={label}
  aria-label={label}
  aria-busy={busy ? 'true' : undefined}
  {disabled}
  {onclick}
>
  {#if busy}
    <LoaderCircle />
  {:else}
    <Icon />
  {/if}
</button>
