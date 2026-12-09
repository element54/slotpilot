<script lang="ts">
  // The only page while no user exists: it creates the first administrator.
  // Once they exist, the address asked for opens again, now as usual.
  import AuthForm from './AuthForm.svelte';
  import Logo from './Logo.svelte';
  import { Api } from './lib/api';
  import { detectLanguage, translate, type MessageKey, type Params } from './lib/i18n';
  import { initialTheme } from './lib/theme';

  const api = new Api();
  const language = detectLanguage(localStorage.getItem('language'), navigator.languages);
  document.documentElement.lang = language;
  document.documentElement.dataset.theme = initialTheme(
    localStorage.getItem('theme'),
    window.matchMedia('(prefers-color-scheme: dark)').matches,
  );

  const t = (key: MessageKey, params?: Params) => translate(language, key, params);
</script>

<main>
  <Logo />
  <AuthForm mode="setup" {api} {t} ondone={() => window.location.reload()} />
</main>

<style>
  main {
    max-width: 480px;
    margin: 0 auto;
    padding: 48px 24px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 24px;
  }

  main :global(form) {
    align-self: stretch;
  }
</style>
