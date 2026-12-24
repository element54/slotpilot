<script lang="ts">
  // Choosing a file: a button like any other (reached by Tab, opened with
  // Enter or Space, the browser's focus ring) that opens the browser's file
  // chooser of a hidden file input, never the input's own look. The files
  // are handed on once chosen and the input is emptied, so that the same
  // file may be chosen again; what a form keeps chosen is shown beside it
  // (`chosen`).
  import type { LucideIcon } from './lib/icons';

  let {
    label,
    icon: Icon,
    accept,
    multiple = false,
    folder = false,
    disabled = false,
    compact = false,
    chosen = null,
    capture,
    onpick,
  }: {
    /** The button's text, e.g. "Import …". */
    label: string;
    icon: LucideIcon;
    /** The kinds of file offered, as the input's `accept`. */
    accept: string;
    multiple?: boolean;
    /** A whole folder is chosen, with all files in it and below; only where
     * `canPickFolders` (lib/files.ts) says the browser can. */
    folder?: boolean;
    disabled?: boolean;
    /** Only the icon, `label` as its tooltip and accessible name. */
    compact?: boolean;
    /** The file a form keeps chosen, shown beside the button. */
    chosen?: string | null;
    /** On phones, take a photo with this camera instead of choosing a file. */
    capture?: 'user' | 'environment';
    /** The files chosen, at least one. */
    onpick: (files: File[]) => void;
  } = $props();

  let input: HTMLInputElement | undefined = $state();

  function picked(target: HTMLInputElement) {
    const files = [...(target.files ?? [])];
    target.value = '';
    if (files.length > 0) onpick(files);
  }
</script>

<span class="file-picker">
  <button
    type="button"
    class:icon-only={compact}
    title={compact ? label : undefined}
    aria-label={compact ? label : undefined}
    {disabled}
    onclick={() => input?.click()}
  >
    <Icon />{#if !compact}{label}{/if}
  </button>
  <input
    bind:this={input}
    type="file"
    hidden
    tabindex="-1"
    {accept}
    {capture}
    {multiple}
    webkitdirectory={folder}
    {disabled}
    onchange={(event) => picked(event.currentTarget)}
  />
  {#if chosen}<span class="file-picker-chosen">{chosen}</span>{/if}
</span>

<style>
  .file-picker {
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .file-picker-chosen {
    color: var(--muted);
    overflow-wrap: anywhere;
  }
</style>
