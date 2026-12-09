<script lang="ts">
  // About SlotPilot, for everyone: the logo, the version of the service,
  // where its source lives and its licence; and in a tab of its own the
  // licences of what SlotPilot ships, in the browser UI and in the service.
  import { filterLicenses, versionLabel, type About, type LicenseEntry } from './lib/about';
  import { apiErrorText, type Api } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import Logo from './Logo.svelte';

  let { api, t }: { api: Api; t: (key: MessageKey, params?: Params) => string } = $props();

  const tabs = ['about', 'licenses'] as const;
  type Tab = (typeof tabs)[number];
  let tab = $state<Tab>('about');

  let about = $state<About | null>(null);
  let error = $state<string | null>(null);
  /** The licences of each part; `null` until loaded. */
  let uiLicenses = $state<LicenseEntry[] | null>(null);
  let serviceLicenses = $state<LicenseEntry[] | null>(null);
  let query = $state('');

  $effect(() => {
    api.about().then(
      (reply) => (about = reply),
      (reason: unknown) => (error = apiErrorText(reason, t)),
    );
  });

  $effect(() => {
    // Loaded only once the tab is opened: the list is long.
    if (tab !== 'licenses' || serviceLicenses !== null) return;
    api.uiLicenses().then((entries) => (uiLicenses = entries));
    api.serviceLicenses().then(
      (entries) => (serviceLicenses = entries),
      () => (serviceLicenses = []),
    );
  });

  const parts = $derived([
    { id: 'ui', title: t('about.licenses_ui'), entries: uiLicenses },
    { id: 'service', title: t('about.licenses_service'), entries: serviceLicenses },
  ]);

  /** Moves between tabs with the arrow keys, as tab lists do. */
  function tabKey(event: KeyboardEvent) {
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;
    if (step === 0) return;
    event.preventDefault();
    tab = tabs[(tabs.indexOf(tab) + step + tabs.length) % tabs.length];
    document.getElementById(`about-tab-${tab}`)?.focus();
  }
</script>

<section class="panel about">
  <h2>{t('about.title')}</h2>
  <div class="tabs" role="tablist" aria-label={t('about.tabs')} tabindex="-1" onkeydown={tabKey}>
    {#each tabs as item (item)}
      <button
        type="button"
        role="tab"
        id={`about-tab-${item}`}
        aria-selected={tab === item}
        aria-controls="about-tab-panel"
        tabindex={tab === item ? 0 : -1}
        onclick={() => (tab = item)}
      >
        {t(`about.tab.${item}`)}
      </button>
    {/each}
  </div>

  <div id="about-tab-panel" role="tabpanel" aria-labelledby={`about-tab-${tab}`}>
    {#if tab === 'about'}
      <div class="identity">
        <Logo height="96px" />
        <p class="tagline">{t('about.tagline')}</p>
      </div>
      {#if error !== null}
        <p class="error">{error}</p>
      {:else if about === null}
        <p class="muted">{t('about.loading')}</p>
      {:else}
        <dl>
          <dt>{t('about.version')}</dt>
          <dd class="mono">{versionLabel(about)}</dd>
          <dt>{t('about.repository')}</dt>
          <dd>
            <a href={about.repository} target="_blank" rel="noreferrer">{about.repository}</a>
          </dd>
          <dt>{t('about.license')}</dt>
          <dd>{t('about.license_text')}</dd>
        </dl>
      {/if}
    {:else}
      <p>{t('about.licenses_hint')}</p>
      <label class="search">
        {t('about.search')}
        <input type="search" bind:value={query} />
      </label>
      {#each parts as part (part.id)}
        <h3>{part.title}</h3>
        {#if part.entries === null}
          <p class="muted">{t('about.loading')}</p>
        {:else if part.entries.length === 0}
          <p class="muted">{t('about.licenses_none')}</p>
        {:else}
          {@const shown = filterLicenses(part.entries, query)}
          <p class="muted">{t('about.licenses_count', { count: shown.length })}</p>
          <ul class="licenses">
            {#each shown as entry (`${entry.name}@${entry.version}`)}
              <li>
                <details>
                  <summary>
                    <span class="name">{entry.name}</span>
                    {#if entry.version !== null}<span class="mono muted">{entry.version}</span>{/if}
                    <span class="license">{entry.license ?? t('about.unknown_license')}</span>
                  </summary>
                  {#if entry.repository !== null}
                    <p>
                      <a href={entry.repository} target="_blank" rel="noreferrer">
                        {entry.repository}
                      </a>
                    </p>
                  {/if}
                  {#each entry.files as file (file.name)}
                    <h4 class="mono">{file.name}</h4>
                    <pre>{file.text}</pre>
                  {:else}
                    <p class="muted">{t('about.no_license_file')}</p>
                  {/each}
                </details>
              </li>
            {/each}
          </ul>
        {/if}
      {/each}
    {/if}
  </div>
</section>

<style>
  /* Wider than a form, for the licence texts. */
  .about {
    max-width: none;
  }

  .tabs {
    display: flex;
    gap: 4px;
    margin-bottom: 12px;
    border-bottom: 1px solid var(--border);
  }

  .tabs button {
    margin-bottom: -1px;
    border: 1px solid transparent;
    border-radius: 6px 6px 0 0;
    background: none;
    color: var(--muted);
  }

  .tabs button[aria-selected='true'] {
    border-color: var(--border);
    border-bottom-color: var(--bg);
    background: var(--bg);
    color: var(--fg);
    font-weight: 600;
  }

  .identity {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    margin: 16px 0;
  }

  .tagline {
    color: var(--muted);
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 8px 16px;
    margin: 0;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .mono {
    font-family: 'JetBrains Mono', ui-monospace, monospace;
  }

  .muted {
    color: var(--muted);
  }

  .search {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-width: 320px;
  }

  h3 {
    margin: 16px 0 4px;
    font-size: 1rem;
  }

  h4 {
    margin: 12px 0 4px;
    font-size: 0.85rem;
  }

  .licenses {
    margin: 0;
    padding: 0;
    list-style: none;
    border-top: 1px solid var(--border);
  }

  .licenses li {
    border-bottom: 1px solid var(--border);
  }

  summary {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 12px;
    padding: 6px 4px;
    cursor: pointer;
  }

  .name {
    font-weight: 600;
  }

  .license {
    margin-left: auto;
    color: var(--muted);
    font-size: 0.9rem;
  }

  details[open] {
    padding-bottom: 8px;
  }

  pre {
    max-height: 320px;
    overflow: auto;
    margin: 0;
    padding: 8px;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    font-size: 0.8rem;
    white-space: pre-wrap;
  }
</style>
