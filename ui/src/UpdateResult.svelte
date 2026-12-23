<script lang="ts">
  // What the check for a new version found (UpdateCheck.svelte): nothing
  // newer, or the packages to download, the page of the release and what
  // changed in every version since. SlotPilot itself downloads nothing.
  import type { UpdateCheck, UpdatePackage } from './lib/api';
  import { formatDate, formatSize } from './lib/format';
  import { HANDBOOK_URL, UPDATE_PAGE } from './lib/help';
  import type { Language, Translate } from './lib/i18n';
  import { pageUrl } from './lib/menu';
  import ReleaseNotes from './ReleaseNotes.svelte';
  import Download from '@lucide/svelte/icons/download';
  import ExternalLink from '@lucide/svelte/icons/external-link';

  let { found, t, language }: { found: UpdateCheck; t: Translate; language: Language } = $props();

  const newest = $derived(found.releases[0]);

  /** What the packages are, and whether one has to be chosen. */
  function packagesHint({ installation, packages }: UpdateCheck): string {
    if (packages.length === 0) return t('update.no_package');
    if (installation === 'deb_desktop' && packages.length > 1) return t('update.both_packages');
    return t(installation === null && packages.length > 1 ? 'update.choose' : 'update.package');
  }

  const packageLabel = ({ kind, size_bytes }: UpdatePackage) =>
    `${t(`update.kind.${kind}`)} (${formatSize(size_bytes, language)})`;
</script>

{#if !newest}
  <p class="success">{t('update.up_to_date', { version: found.current })}</p>
{:else}
  <p class="available">
    {t('update.available', {
      version: newest.version,
      date: formatDate(newest.published_at, language),
    })}
  </p>
  <p class="hint">{packagesHint(found)}</p>
  <div class="buttons">
    {#each found.packages as file (file.name)}
      <a class="button" href={file.url} target="_blank" rel="noreferrer" title={file.name}>
        <Download />{packageLabel(file)}
      </a>
    {/each}
    <a class="button" href={newest.url} target="_blank" rel="noreferrer">
      <ExternalLink />{t('update.release_page')}
    </a>
  </div>
  {#if found.checksums_url && found.packages.length > 0}
    <p class="hint">
      <a href={found.checksums_url} target="_blank" rel="noreferrer">{t('update.checksums')}</a>
    </p>
  {/if}
  <p>
    {t('update.backup_first')}
    <a href={pageUrl('backup')}>{t('update.to_backup')}</a> ·
    <a href={`${HANDBOOK_URL}${UPDATE_PAGE}`} target="_blank" rel="noopener">
      {t('update.handbook')}
    </a>
  </p>
  <div>
    {#each found.releases as release (release.version)}
      <details class="fold">
        <summary>{t('update.changes', { version: release.version })}</summary>
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (it scrolls) -->
        <div
          class="changes"
          role="region"
          tabindex="0"
          aria-label={t('update.changes', { version: release.version })}
        >
          {#if release.notes.trim() === ''}
            <p class="muted">{t('update.no_notes')}</p>
          {:else}
            <ReleaseNotes notes={release.notes} />
          {/if}
        </div>
      </details>
    {/each}
  </div>
{/if}

<style>
  p {
    margin: 0;
  }

  .available {
    font-weight: 600;
  }

  summary {
    padding: 6px 0;
  }

  .changes {
    max-height: 420px;
    overflow-y: auto;
    padding: 8px 12px;
    border-radius: 10px;
    background: var(--bg);
    font-size: 0.9em;
  }
</style>
