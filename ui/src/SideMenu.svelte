<script lang="ts">
  // The side menu shared by race control and the race views: the pages the
  // role may open, the race views, the login, language and theme. Pages and
  // views are links, so they also work from a page that is not race control;
  // `onpage` and `onview` open them in place instead.
  import type { Me, Role } from './lib/api'
  import { languages, type Language, type MessageKey, type Params } from './lib/i18n'
  import { menuFor, pageUrl, type Entry, type Page } from './lib/menu'
  import type { Theme } from './lib/theme'
  import type { Design } from './lib/views/route'

  let {
    t,
    me,
    role,
    current,
    overlay = false,
    viewHref,
    onpage,
    onview,
    onclose,
    onlogout,
    language,
    theme,
    onlanguage,
    ontheme,
  }: {
    t: (key: MessageKey, params?: Params) => string
    me: Me | null
    role: Role | null
    /** The page or view shown. */
    current: { page: Page } | { view: Design }
    /** Whether the menu always lies over the page; else only on narrow
     * screens. */
    overlay?: boolean
    /** The link of a race view. */
    viewHref: (view: Design) => string
    onpage?: (page: Page) => void
    onview?: (view: Design) => void
    onclose: () => void
    onlogout: () => void
    language: Language
    theme: Theme
    onlanguage: (language: Language) => void
    ontheme: (theme: Theme) => void
  } = $props()

  const pageLabels: Record<Page, MessageKey> = {
    race: 'nav.race',
    results: 'results.title',
    log: 'log.title',
    roster: 'roster.title',
    race_profiles: 'profiles.races',
    track_profiles: 'profiles.tracks',
    users: 'users.title',
    track_test: 'wiring.page',
    connector_test: 'connector_test.page',
    backup: 'backup.title',
    account: 'password.title',
    login: 'auth.login',
  }

  const isCurrent = (entry: Entry) =>
    ('page' in entry && 'page' in current && entry.page === current.page) ||
    ('view' in entry && 'view' in current && entry.view === current.view)

  const keyOf = (entry: Entry) =>
    'page' in entry ? entry.page : 'view' in entry ? `view:${entry.view}` : entry.href

  /** A click on a link that this page handles itself; with a modifier key,
   * the browser opens it as usual (e.g. in a new tab). */
  function inPlace(event: MouseEvent, handle: (() => void) | null) {
    if (handle === null || event.ctrlKey || event.metaKey || event.shiftKey || event.button !== 0) {
      return
    }
    event.preventDefault()
    handle()
  }

  const pageHandler = (page: Page) => (onpage ? () => onpage(page) : null)
  const viewHandler = (view: Design) => (onview ? () => onview(view) : null)
</script>

<svelte:window
  onkeydown={(event) => {
    if (overlay && event.key === 'Escape') onclose()
  }}
/>

{#if overlay}
  <div class="backdrop no-print" aria-hidden="true" onclick={onclose}></div>
{/if}
<aside class="menu no-print" class:overlay id="menu" aria-label={t('nav.menu')}>
  <div class="menu-head">
    <span>{t('nav.menu')}</span>
    <button class="menu-toggle" title={t('nav.menu.close')} onclick={onclose}>
      <span aria-hidden="true">«</span>
      <span class="visually-hidden">{t('nav.menu.close')}</span>
    </button>
  </div>
  <nav>
    {#each menuFor(role) as group (group.section)}
      <section>
        <h2>{t(`nav.section.${group.section}`)}</h2>
        <ul>
          {#each group.entries as entry (keyOf(entry))}
            <li>
              {#if 'page' in entry}
                {@const page = entry.page}
                <a
                  class="entry"
                  href={pageUrl(page)}
                  aria-current={isCurrent(entry) ? 'page' : undefined}
                  onclick={(event) => inPlace(event, pageHandler(page))}
                >
                  {t(pageLabels[page])}
                </a>
              {:else if 'view' in entry}
                {@const view = entry.view}
                <a
                  class="entry"
                  href={viewHref(view)}
                  aria-current={isCurrent(entry) ? 'page' : undefined}
                  onclick={(event) => inPlace(event, viewHandler(view))}
                >
                  {t(`view.design.${view}`)}
                </a>
              {:else}
                <a class="entry" href={entry.href}>{t('nav.view_chooser')}</a>
              {/if}
            </li>
          {/each}
        </ul>
      </section>
    {/each}
  </nav>

  <div class="menu-foot">
    {#if me?.state === 'logged_in'}
      <a
        class="entry"
        href={pageUrl('account')}
        aria-current={'page' in current && current.page === 'account' ? 'page' : undefined}
        onclick={(event) => inPlace(event, pageHandler('account'))}
      >
        {me.user.name}
        <span class="role">{t(`role.${me.user.role}`)}</span>
      </a>
      <button onclick={onlogout}>{t('auth.logout')}</button>
    {:else if me?.state === 'logged_out'}
      <a
        class="entry"
        href={pageUrl('login')}
        aria-current={'page' in current && current.page === 'login' ? 'page' : undefined}
        onclick={(event) => inPlace(event, pageHandler('login'))}
      >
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
    font-size: 16px;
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

  .menu h2 {
    margin: 0 0 6px 10px;
    font-size: 13px;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
  }

  .menu ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .entry {
    display: flex;
    flex-direction: column;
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

  .role {
    font-size: 13px;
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

  .menu-toggle {
    font-size: 20px;
    line-height: 1;
    padding: 8px 12px;
  }

  .menu.overlay {
    position: fixed;
    left: 0;
    z-index: 20;
    box-shadow: 0 0 24px rgb(0 0 0 / 0.3);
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
      box-shadow: 0 0 24px rgb(0 0 0 / 0.3);
    }
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
