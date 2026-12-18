<script lang="ts">
  // The only page while no user exists: it creates the first administrator.
  // Once they exist, the address asked for opens again, now as usual.
  import AuthForm from './AuthForm.svelte';
  import HandbookLink from './HandbookLink.svelte';
  import Logo from './Logo.svelte';
  import { Api } from './lib/api';
  import { translate, type MessageKey, type Params } from './lib/i18n';
  import { browserLanguage, browserScheme, showPageIn } from './lib/look';

  const api = new Api();
  const language = browserLanguage();
  showPageIn(language, browserScheme());

  const t = (key: MessageKey, params?: Params) => translate(language, key, params);
</script>

<main>
  <HandbookLink {t} place="setup" corner />
  <Logo slotpilot />
  <AuthForm mode="setup" {api} {t} ondone={() => window.location.reload()} />
</main>

<style>
  main {
    position: relative;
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
