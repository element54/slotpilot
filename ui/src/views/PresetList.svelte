<!-- The presets saved in the service, a row each: everyone opens one here
     or shows its QR code; race control also edits, renames and deletes it,
     and ticks which the side menu lists under the displays. The preset
     loaded into the setup is marked. -->
<script lang="ts">
  import DataTable from '../DataTable.svelte';
  import DeleteButton from '../DeleteButton.svelte';
  import IconButton from '../IconButton.svelte';
  import type { Preset } from '../lib/api';
  import type { Translate } from '../lib/i18n';
  import type { Column } from '../lib/table';
  import { presetUrl } from '../lib/views/route';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import Pencil from '@lucide/svelte/icons/pencil';
  import QrCode from '@lucide/svelte/icons/qr-code';
  import TextCursorInput from '@lucide/svelte/icons/text-cursor-input';

  interface Props {
    t: Translate;
    presets: readonly Preset[];
    /** The slug of the preset loaded into the setup, if any. */
    current: string | null;
    mayManage: boolean;
    onqr: (preset: Preset) => void;
    onedit: (preset: Preset) => void;
    onrename: (preset: Preset) => void;
    ondelete: (preset: Preset) => void;
    /** Lists the preset in the side menu, or not. */
    onmenu: (preset: Preset, inMenu: boolean) => void;
  }

  let { t, presets, current, mayManage, onqr, onedit, onrename, ondelete, onmenu }: Props =
    $props();

  const columns = $derived<Column<Preset>[]>([
    { id: 'name', label: t('view.preset_name'), sort: (row) => row.name },
    ...(mayManage ? [{ id: 'menu', label: t('view.preset_in_menu') }] : []),
    { id: 'actions', label: '' },
  ]);
</script>

<div class="preset-list">
  <DataTable
    rows={presets}
    {columns}
    key={(row) => row.slug}
    {t}
    label={t('view.presets')}
    empty={t('view.presets_none')}
    search={false}
    rowClass={(row) => (row.slug === current ? 'picked' : '')}
  >
    {#snippet cell(preset, column)}
      {#if column.id === 'name'}
        <strong>{preset.name}</strong>
      {:else if column.id === 'menu'}
        <input
          type="checkbox"
          aria-label={`${t('view.preset_in_menu')}: ${preset.name}`}
          checked={preset.in_menu}
          onchange={(event) => onmenu(preset, event.currentTarget.checked)}
        />
      {:else}
        <div class="row-actions">
          <a
            class="button icon-only"
            href={presetUrl(preset.slug)}
            title={t('view.preset_open')}
            aria-label={t('view.preset_open')}
          >
            <ExternalLink />
          </a>
          <IconButton icon={QrCode} label={t('view.preset_qr')} onclick={() => onqr(preset)} />
          {#if mayManage}
            <IconButton
              icon={Pencil}
              label={t('view.preset_edit')}
              onclick={() => onedit(preset)}
            />
            <IconButton
              icon={TextCursorInput}
              label={t('view.preset_rename')}
              onclick={() => onrename(preset)}
            />
            <DeleteButton label={t('view.preset_delete')} onclick={() => ondelete(preset)} />
          {/if}
        </div>
      {/if}
    {/snippet}
  </DataTable>
</div>

<style>
  /* The preset loaded into the setup. */
  .preset-list :global(tr.picked > td) {
    background: var(--row-hover);
  }
</style>
