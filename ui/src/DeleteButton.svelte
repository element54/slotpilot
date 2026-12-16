<script lang="ts">
  // The small button that deletes or removes something in a table row or
  // list, with the one delete icon of the app (Trash; text buttons that
  // delete show the same). Deleting something stored asks first
  // (`confirmDelete` in lib/confirm.ts); removing a row from a form being
  // edited does not, since Cancel undoes it.
  import IconButton from './IconButton.svelte';
  import Trash from '@lucide/svelte/icons/trash';

  let {
    label,
    onclick,
    disabled = false,
  }: {
    /** Its tooltip and accessible name, e.g. "Delete". */
    label: string;
    onclick: () => void;
    disabled?: boolean;
  } = $props();
</script>

<IconButton icon={Trash} {label} {onclick} {disabled} />
