<script lang="ts">
  // The side menu shared by race control and the race views: the pages the
  // role may open, in sections with groups by task, the displays (the
  // presets marked for the menu, each with the icon of its view), the
  // handbook (in a new tab), the login, language and colour scheme. Pages
  // and presets are links, so they also work from a page that is not race
  // control; `onpage` opens pages in place instead.
  import { untrack } from 'svelte';
  import type { Me, Role } from './lib/api';
  import { languages, type Language, type MessageKey, type Params } from './lib/i18n';
  import {
    entriesOf,
    entryUrl,
    foldOpen,
    lastEntry,
    menuFor,
    pageUrl,
    parseFolds,
    storeFold,
    type Entry,
    type Fold,
    type Page,
  } from './lib/menu';
  import type { ColorScheme } from './lib/theme';
  import { pageIcons } from './lib/icons';
  import { viewEntry } from './lib/views/directory';
  import { viewFromPreset } from './lib/views/route';
  import { HANDBOOK_URL } from './lib/help';
  import BookOpen from '@lucide/svelte/icons/book-open';
  import LogOut from '@lucide/svelte/icons/log-out';
  import Moon from '@lucide/svelte/icons/moon';
  import PanelLeftClose from '@lucide/svelte/icons/panel-left-close';
  import Sun from '@lucide/svelte/icons/sun';

  let {
    t,
    me,
    role,
    current,
    overlay = false,
    onpage,
    onclose,
    onlogout,
    language,
    theme,
    onlanguage,
    ontheme,
  }: {
    t: (key: MessageKey, params?: Params) => string;
    me: Me | null;
    role: Role | null;
    /** The page shown, or the path of a race view shown (a preset's is
     * current while the address is the preset's). */
    current: { page: Page } | { path: string };
    /** Whether the menu always lies over the page; else only on narrow
     * screens. */
    overlay?: boolean;
    onpage?: (page: Page) => void;
    onclose: () => void;
    onlogout: () => void;
    language: Language;
    theme: ColorScheme;
    onlanguage: (language: Language) => void;
    ontheme: (theme: ColorScheme) => void;
  } = $props();

  const pageLabels: Record<Page, MessageKey> = {
    race: 'nav.race',
    results: 'results.title',
    records: 'records.title',
    statistics: 'statistics.title',
    series: 'series.title',
    evenings: 'evening.title',
    log: 'log.title',
    analysis: 'analysis.title',
    drivers: 'roster.drivers',
    teams: 'teams.title',
    cars: 'roster.cars',
    race_profiles: 'profiles.races',
    slideshow: 'slideshow_settings.title',
    signups: 'signup.desk.page',
    lap_log: 'lap_log.title',
    command_log: 'command_log.title',
    track_profiles: 'profiles.tracks',
    osrp_devices: 'osrp_devices.title',
    users: 'users.title',
    api_tokens: 'tokens.title',
    extensions: 'extensions.title',
    track_test: 'wiring.page',
    connector_test: 'connector_test.page',
    backup: 'backup.title',
    data_import: 'data_import.title',
    service: 'service.title',
    login_settings: 'settings.login_title',
    browser_settings: 'browser_settings.title',
    result_settings: 'result_settings.title',
    view_chooser: 'nav.view_chooser',
    network_settings: 'network_settings.title',
    speech_settings: 'speech_settings.title',
    about: 'about.title',
    account: 'password.title',
    login: 'auth.login',
  };

  const isCurrent = (entry: Entry) =>
    'page' in entry
      ? 'page' in current && entry.page === current.page
      : 'path' in current && entryUrl(entry) === current.path;

  const keyOf = (entry: Entry) => ('page' in entry ? entry.page : `preset:${entry.preset.slug}`);

  /** Where this browser keeps which sections and groups it opened. */
  const FOLDS_KEY = 'menu-folds';
  const stored = parseFolds(localStorage.getItem(FOLDS_KEY));
  /** Which sections and groups are open. Those holding the page shown
   * when the menu appeared start open (looked up in the whole menu, since
   * the login may not be known yet). */
  const opened = $state<Partial<Record<Fold, boolean>>>({});
  untrack(() => {
    for (const { section, items } of menuFor('admin')) {
      opened[section] = foldOpen(section, stored, entriesOf(items).some(isCurrent));
      for (const item of items) {
        if ('group' in item) {
          opened[item.group] = foldOpen(item.group, stored, item.entries.some(isCurrent));
        }
      }
    }
  });
  const isOpen = (fold: Fold) => opened[fold] ?? foldOpen(fold, stored, false);

  /** Opens or closes `fold` and keeps the choice in this browser. */
  function toggleFold(event: MouseEvent, fold: Fold) {
    event.preventDefault();
    const open = !isOpen(fold);
    opened[fold] = open;
    localStorage.setItem(
      FOLDS_KEY,
      storeFold(parseFolds(localStorage.getItem(FOLDS_KEY)), fold, open),
    );
  }

  /** A click on a link that this page handles itself; with a modifier key,
   * the browser opens it as usual (e.g. in a new tab). */
  function inPlace(event: MouseEvent, handle: (() => void) | null) {
    if (handle === null || event.ctrlKey || event.metaKey || event.shiftKey || event.button !== 0) {
      return;
    }
    event.preventDefault();
    handle();
  }

  const pageHandler = (page: Page) => (onpage ? () => onpage(page) : null);

  /** The icon of the view a preset shows; the chooser's for one not known. */
  const presetIcon = (settings: Record<string, unknown>) =>
    viewEntry(viewFromPreset(settings).design)?.icon ?? pageIcons.view_chooser;
</script>

{#snippet link(entry: Entry)}
  {#if 'page' in entry}
    {@const page = entry.page}
    {@const Icon = pageIcons[page]}
    <a
      class="entry"
      href={pageUrl(page)}
      aria-current={isCurrent(entry) ? 'page' : undefined}
      onclick={(event) => inPlace(event, pageHandler(page))}
    >
      <Icon />
      {t(pageLabels[page])}
    </a>
  {:else}
    <!-- A preset opens as the view chooser opens it, as a page of its own. -->
    {@const Icon = presetIcon(entry.preset.settings)}
    <a class="entry" href={entryUrl(entry)} aria-current={isCurrent(entry) ? 'page' : undefined}>
      <Icon />
      {entry.preset.name}
    </a>
  {/if}
{/snippet}

<svelte:window
  onkeydown={(event) => {
    if (overlay && event.key === 'Escape') onclose();
  }}
/>

{#if overlay}
  <div class="backdrop no-print" aria-hidden="true" onclick={onclose}></div>
{/if}
<aside class="menu no-print" class:overlay id="menu" aria-label={t('nav.menu')}>
  <div class="menu-head">
    <span>{t('nav.menu')}</span>
    <button class="icon-only" title={t('nav.menu.close')} onclick={onclose}>
      <PanelLeftClose />
      <span class="visually-hidden">{t('nav.menu.close')}</span>
    </button>
  </div>
  <nav>
    {#each menuFor(role, me?.state === 'logged_in') as group (group.section)}
      <details class="fold" open={isOpen(group.section)}>
        <summary onclick={(event) => toggleFold(event, group.section)}>
          <h2>{t(`nav.section.${group.section}`)}</h2>
        </summary>
        <ul>
          {#each group.items as item ('group' in item ? `group:${item.group}` : keyOf(item))}
            <li>
              {#if 'group' in item}
                <details class="fold group" open={isOpen(item.group)}>
                  <summary onclick={(event) => toggleFold(event, item.group)}>
                    <h3>{t(`nav.group.${item.group}`)}</h3>
                  </summary>
                  <ul>
                    {#each item.entries as entry (keyOf(entry))}
                      <li>{@render link(entry)}</li>
                    {/each}
                  </ul>
                </details>
              {:else}
                {@render link(item)}
              {/if}
            </li>
          {/each}
        </ul>
      </details>
    {/each}
    <a class="entry" href={HANDBOOK_URL} target="_blank" rel="noopener">
      <BookOpen />
      {t('nav.handbook')}
    </a>
    {@render link(lastEntry)}
  </nav>

  <div class="menu-foot">
    {#if me?.state === 'logged_in'}
      <a
        class="entry"
        href={pageUrl('account')}
        aria-current={'page' in current && current.page === 'account' ? 'page' : undefined}
        onclick={(event) => inPlace(event, pageHandler('account'))}
      >
        <pageIcons.account />
        <span class="who">
          {me.user.name}
          <span class="role">{t(`role.${me.user.role}`)}</span>
        </span>
      </a>
      <button onclick={onlogout}><LogOut />{t('auth.logout')}</button>
    {:else if me?.state === 'logged_out'}
      <a
        class="entry"
        href={pageUrl('login')}
        aria-current={'page' in current && current.page === 'login' ? 'page' : undefined}
        onclick={(event) => inPlace(event, pageHandler('login'))}
      >
        <pageIcons.login />
        {t('auth.login')}
      </a>
    {/if}
    <div class="menu-settings">
      <label>
        <span class="visually-hidden">{t('settings.language')}</span>
        <select
          value={language}
          onchange={(event) => onlanguage(event.currentTarget.value as Language)}
        >
          {#each languages as code (code)}
            <option value={code}>{code.toUpperCase()}</option>
          {/each}
        </select>
      </label>
      <button onclick={() => ontheme(theme === 'dark' ? 'light' : 'dark')}>
        {#if theme === 'dark'}<Sun />{:else}<Moon />{/if}
        {t(theme === 'dark' ? 'settings.theme.light' : 'settings.theme.dark')}
      </button>
    </div>
  </div>
</aside>

<style>
  .menu {
    position: sticky;
    top: 0;
    flex: none;
    width: 240px;
    height: 100vh;
    box-sizing: border-box;
    overflow-y: auto;
    padding: 20px 14px;
    display: flex;
    flex-direction: column;
    gap: 20px;
    background: var(--surface);
    border-right: 1px solid var(--border);
    color: var(--fg);
    font-family: system-ui, sans-serif;
    font-size: var(--text-lg);
    text-align: left;
  }

  .menu-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-left: 10px;
    font-weight: 700;
  }

  .menu nav {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  /* The arrow and its spacing are the global details.fold. */
  .fold > summary {
    padding: 4px 10px;
    border-radius: 8px;
    color: var(--muted);
  }

  .fold > summary:hover {
    background: var(--bg);
  }

  .menu h2,
  .menu h3 {
    margin: 0;
    font-size: var(--text-sm);
    font-weight: 700;
  }

  /* A section's title in capitals; a group's within it written as is, so
     the two do not look alike. */
  .menu h2 {
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .menu h3 {
    font-size: var(--text-md);
    font-weight: 600;
  }

  .group {
    margin-top: 4px;
  }

  .group[open] > summary {
    margin-bottom: 2px;
  }

  .menu ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  /* A group's entries indented, with a fine line down from its arrow; a
     little less room around an entry's name, so the longer ones still
     fit on one line. */
  .menu .group > ul {
    margin-left: 12px;
    border-left: 1px solid var(--border);
  }

  .group .entry {
    gap: 8px;
    padding-inline: 6px;
  }

  .entry {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    box-sizing: border-box;
    text-align: left;
    text-decoration: none;
    color: var(--fg);
    background: none;
    border: none;
    border-left: 4px solid transparent;
    border-radius: 8px;
    padding: 8px 10px;
    cursor: pointer;
  }

  .entry:hover {
    background: var(--bg);
  }

  .entry[aria-current='page'] {
    background: var(--bg);
    border-left-color: var(--accent);
    font-weight: 700;
  }

  .entry :global(svg.lucide) {
    color: var(--muted);
  }

  .entry[aria-current='page'] :global(svg.lucide) {
    color: var(--accent);
  }

  .who {
    display: flex;
    flex-direction: column;
  }

  .role {
    font-size: var(--text-sm);
    font-weight: 400;
    color: var(--muted);
  }

  .menu-foot {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 16px;
    border-top: 1px solid var(--border);
  }

  .menu-settings {
    display: flex;
    gap: 8px;
  }

  .menu.overlay {
    position: fixed;
    left: 0;
    z-index: 20;
    box-shadow: 0 0 24px var(--shadow);
  }

  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 19;
    background: var(--backdrop);
  }

  @media (max-width: 800px) {
    .menu {
      position: fixed;
      left: 0;
      z-index: 10;
      box-shadow: 0 0 24px var(--shadow);
    }
  }
</style>
