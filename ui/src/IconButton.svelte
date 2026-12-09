<script lang="ts">
  // A small button that shows only its icon, e.g. in a table row; the
  // label is its accessible name and tooltip.
  import type { LucideIcon } from './lib/icons';

  let {
    icon: Icon,
    label,
    onclick,
    disabled = false,
  }: {
    icon: LucideIcon;
    label: string;
    onclick: () => void;
    disabled?: boolean;
  } = $props();
</script>

<button type="button" class="icon-only" title={label} aria-label={label} {disabled} {onclick}>
  <Icon />
</button>
