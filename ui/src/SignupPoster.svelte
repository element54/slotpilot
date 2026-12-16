<script lang="ts">
  // The two QR codes of the sign-up side by side, numbered: 1. join the
  // Wi-Fi, 2. open the sign-up page. Without a Wi-Fi set, only the link's.
  // The slide show's slide and the printed notice show it; the notice also
  // writes out the network's name and password for phones that cannot
  // read a Wi-Fi code. QR codes stay black on white in every theme.
  import type { MessageKey, Params } from './lib/i18n';
  import { qrUrl, signupLink, wifiQrUrl } from './lib/signup';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    /** The key of the opening. */
    key: string;
    /** Where phones reach the service. */
    base: string;
    /** The Wi-Fi's name; `null` without one. */
    wifiName: string | null;
    /** The password written out (the printed notice); `null` to leave it out. */
    wifiPassword?: string | null;
  }

  let { t, key, base, wifiName, wifiPassword = null }: Props = $props();

  const link = $derived(signupLink(base, key));
</script>

<div class="signup-poster">
  {#if wifiName !== null}
    <figure>
      <span class="step">1.</span>
      <img src={wifiQrUrl(key)} alt={t('signup.poster.wifi_alt')} />
      <figcaption>
        <strong>{t('signup.poster.wifi')}</strong>
        <span>{wifiName}</span>
        {#if wifiPassword}
          <span class="secret">{t('signup.poster.password', { password: wifiPassword })}</span>
        {/if}
      </figcaption>
    </figure>
  {/if}
  <figure>
    {#if wifiName !== null}<span class="step">2.</span>{/if}
    <img src={qrUrl(link)} alt={t('signup.poster.link_alt')} />
    <figcaption>
      <strong>{t('signup.poster.link')}</strong>
      <span class="address">{link}</span>
    </figcaption>
  </figure>
</div>

<style>
  .signup-poster {
    display: flex;
    justify-content: center;
    align-items: flex-start;
    gap: var(--poster-gap, 6%);
    width: 100%;
  }

  figure {
    margin: 0;
    flex: 1 1 0;
    max-width: var(--poster-code, 40%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.4em;
    text-align: center;
  }

  .step {
    font-size: 1.6em;
    font-weight: 700;
    line-height: 1;
  }

  img {
    width: 100%;
    aspect-ratio: 1;
    background: #fff;
    border-radius: 4px;
  }

  figcaption {
    display: flex;
    flex-direction: column;
    gap: 0.2em;
  }

  figcaption strong {
    font-size: 1.15em;
  }

  .address {
    font-size: 0.7em;
    overflow-wrap: anywhere;
    opacity: 0.8;
  }

  .secret {
    font-family: var(--mono, monospace);
  }
</style>
