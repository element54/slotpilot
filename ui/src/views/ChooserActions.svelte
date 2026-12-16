<script lang="ts">
  // The view chooser's actions on the view being set up, in view while the
  // settings scroll: a column at the right on wide screens, a bar at the
  // bottom on narrow ones (container `chooser`). Opening the view, its link
  // to copy, its QR code (shown large on a click), and saving it as a
  // preset under a name asked in a dialog; a preset loaded for editing is
  // updated, or saved again as a new one.
  import type { Snippet } from 'svelte';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import QrCode from '@lucide/svelte/icons/qr-code';
  import HelpTip from '../HelpTip.svelte';
  import { qrUrl, type Preset } from '../lib/api';
  import { pageUrl } from '../lib/menu';
  import type { Translate } from '../lib/i18n';
  import PresetNameDialog from './PresetNameDialog.svelte';

  let {
    t,
    title,
    summary,
    address,
    link,
    empty,
    addressNote,
    onenlarge,
    mayManage,
    current,
    presetLink,
    saved,
    error,
    oncreate,
    onupdate,
    onlogin,
  }: {
    t: Translate;
    /** The design's name. */
    title: string;
    /** A short line on the rest of the view: lanes, winner screen, sound. */
    summary: string;
    /** Where the view opens, relative to this page. */
    address: string;
    /** The view's link for other devices. */
    link: string;
    /** No lane is chosen: nothing to open, copy or save. */
    empty: boolean;
    /** Says which address links carry, or why phones cannot reach it. */
    addressNote: Snippet;
    /** Shows `link`'s QR code large, with the preset's `name` if any. */
    onenlarge: (link: string, name: string | null) => void;
    /** Whether this login may save presets. */
    mayManage: boolean;
    /** The preset loaded or saved last, if any. */
    current: Preset | null;
    /** The link of `current`. */
    presetLink: string | null;
    /** The name of the preset just saved, while that is said. */
    saved: string | null;
    error: string | null;
    /** Saves a new preset under `name`; the error's text if that failed. */
    oncreate: (name: string) => Promise<string | null>;
    onupdate: () => void;
    /** Opens the login page. */
    onlogin: () => void;
  } = $props();

  let asking = $state(false);
  let copied = $state(false);
  let linkField: HTMLInputElement | undefined = $state();

  async function copy() {
    try {
      await navigator.clipboard.writeText(link);
      copied = true;
      setTimeout(() => (copied = false), 2_000);
    } catch {
      // No clipboard outside secure contexts (plain http on the LAN):
      // select the link so that it can be copied by hand.
      linkField?.select();
    }
  }
</script>

<aside class="actions-bar" aria-label={t('view.actions')}>
  <div class="head">
    <strong>{title}</strong>
    {#if summary}<span class="summary">{summary}</span>{/if}
  </div>

  {#if empty}
    <button class="primary open" disabled>{t('view.open')}</button>
  {:else}
    <a class="button primary open" href={address}><ExternalLink />{t('view.open')}</a>
  {/if}

  <div class="link-row">
    <input
      readonly
      aria-label={t('view.link')}
      value={link}
      bind:this={linkField}
      onfocus={(event) => event.currentTarget.select()}
    />
    <button onclick={copy} disabled={empty}>{copied ? t('view.copied') : t('view.copy')}</button>
  </div>
  <div class="address">{@render addressNote()}</div>

  {#if !empty}
    <button
      type="button"
      class="qr-button"
      title={t('view.qr_enlarge')}
      onclick={() => onenlarge(link, null)}
    >
      <img class="qr" src={qrUrl(link)} alt={t('view.qr_alt', { link })} width="140" height="140" />
    </button>
    <button
      type="button"
      class="qr-small"
      title={t('view.qr_enlarge')}
      onclick={() => onenlarge(link, null)}
    >
      <QrCode />{t('view.preset_qr')}
    </button>
  {/if}

  <div class="presets">
    <div class="presets-head">
      {t('view.presets')}<HelpTip {t} text={t('view.presets_hint')} />
    </div>
    {#if !mayManage}
      <p class="hint">
        {t('view.presets_login')}
        <a
          href={pageUrl('login')}
          onclick={(event) => {
            event.preventDefault();
            onlogin();
          }}
        >
          {t('auth.login')}
        </a>
      </p>
    {:else if current}
      <button class="primary" onclick={onupdate} disabled={empty}>
        {t('view.preset_update', { name: current.name })}
      </button>
      <button onclick={() => (asking = true)} disabled={empty}>{t('view.preset_save')}</button>
    {:else}
      <button onclick={() => (asking = true)} disabled={empty}>{t('view.preset_save_as')}</button>
    {/if}
    {#if saved !== null}
      <p class="success" role="status">{t('view.preset_saved', { name: saved })}</p>
    {/if}
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    {#if current && presetLink}
      {@const shown = presetLink}
      {@const name = current.name}
      <div class="preset-link">
        <label>
          <span>{t('view.preset_link', { name })}</span>
          <input readonly value={shown} onfocus={(event) => event.currentTarget.select()} />
        </label>
        <button type="button" onclick={() => onenlarge(shown, name)}>
          <QrCode />{t('view.preset_qr')}
        </button>
      </div>
    {/if}
  </div>
</aside>

{#if asking}
  <PresetNameDialog
    {t}
    title={t('view.preset_dialog_title')}
    onsave={oncreate}
    onclose={() => (asking = false)}
  />
{/if}

<style>
  .actions-bar {
    position: sticky;
    top: 16px;
    flex: 0 0 300px;
    box-sizing: border-box;
    max-height: calc(100vh - 32px);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface);
  }

  .head {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .summary {
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .open {
    text-align: center;
  }

  .link-row {
    display: flex;
    gap: 6px;
  }

  .link-row input {
    flex: 1 1 auto;
    min-width: 0;
    font-family: var(--font-mono);
    font-size: var(--text-sm);
  }

  .address :global(p) {
    margin: 0;
    font-size: var(--text-sm);
  }

  .qr-button {
    align-self: flex-start;
    padding: 0;
    border: none;
    background: none;
    cursor: zoom-in;
    line-height: 0;
  }

  .qr {
    max-width: 100%;
    height: auto;
    border-radius: 8px;
    border: 1px solid var(--border);
  }

  .qr-small {
    display: none;
  }

  .presets {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--border);
  }

  .presets-head {
    color: var(--muted);
    font-weight: 600;
    font-size: var(--text-sm);
  }

  .presets p {
    margin: 0;
  }

  .preset-link {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .preset-link label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--text-sm);
  }

  .preset-link input {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
  }

  .preset-link button {
    align-self: flex-start;
  }

  /* Narrow: a bar at the bottom with only what is needed on the go. */
  @container chooser (max-width: 720px) {
    .actions-bar {
      top: auto;
      bottom: 0;
      flex: none;
      max-height: none;
      overflow: visible;
      flex-direction: row;
      flex-wrap: wrap;
      gap: 8px;
      padding: 10px 12px;
      border-radius: 10px 10px 0 0;
      box-shadow: 0 -4px 16px rgb(0 0 0 / 0.15);
    }

    .head,
    .address,
    .qr-button,
    .presets-head,
    .preset-link {
      display: none;
    }

    .link-row {
      flex: 1 1 100%;
      order: -1;
    }

    .qr-small {
      display: inline-block;
    }

    .presets {
      display: contents;
    }

    .presets p {
      flex: 1 1 100%;
    }
  }
</style>
