<script lang="ts">
  import { withPickNames } from './lib/driverNames';
  import { limitParams, limits } from './lib/limits';
  // Guests signing themselves up, for race control: the sign-up desk
  // (open for some hours with a new key, closed by hand or by itself), its
  // link and QR codes with a printable A4 notice, the Wi-Fi shown beside
  // them (administrators), and the sign-ups: each waiting one accepted (a
  // new driver, and the new car), merged with a driver of the same name, or
  // rejected; those decided in the last week below. New sign-ups come in
  // while the page is open.
  import Check from '@lucide/svelte/icons/check';
  import CirclePlay from '@lucide/svelte/icons/circle-play';
  import CircleStop from '@lucide/svelte/icons/circle-stop';
  import Merge from '@lucide/svelte/icons/merge';
  import Printer from '@lucide/svelte/icons/printer';
  import X from '@lucide/svelte/icons/x';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import CopyField from './CopyField.svelte';
  import HelpTip from './HelpTip.svelte';
  import Notice from './Notice.svelte';
  import SettingsForm from './SettingsForm.svelte';
  import SignupPoster from './SignupPoster.svelte';
  import PrintHeader from './PrintHeader.svelte';
  import { appearance } from './lib/appearance/state.svelte';
  import { EditorForm } from './lib/editorForm.svelte';
  import {
    failureText,
    type Api,
    type Driver,
    type Role,
    type Signup,
    type SignupDecision,
    type SignupDesk,
  } from './lib/api';
  import { confirmDialog } from './lib/confirm';
  import { linkBase } from './lib/displayAddress';
  import { formatWhen } from './lib/format';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { fail, ok, type Outcome } from './lib/notice';
  import { can } from './lib/permissions';
  import { poll } from './lib/poll';
  import { loadPrintSettings, printTrackLogo, printoutLogos } from './lib/printLogo';
  import { signupLink } from './lib/signup';
  import type { DisplayAddress, PrintSettings } from './lib/api';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    role: Role | null;
    onloginchange: () => void;
  }

  let { api, t, language, role, onloginchange }: Props = $props();

  let desk = $state<SignupDesk | null>(null);
  let signups = $state<Signup[]>([]);
  let drivers = $state<Driver[]>([]);
  let loadError = $state<string | null>(null);
  let notice = $state<Outcome | null>(null);
  let hours = $state<number | null>(null);
  let busy = $state(false);
  let printing = $state(false);
  let display = $state<DisplayAddress | null>(null);
  let mergeWith = $state<Record<number, string>>({});

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);
  const base = $derived(linkBase(window.location, display));
  const pending = $derived(signups.filter((signup) => signup.state === 'pending'));
  const decided = $derived(signups.filter((signup) => signup.state !== 'pending').reverse());
  const driverName = (id: number) => drivers.find((driver) => driver.id === id)?.name ?? `#${id}`;

  async function load() {
    try {
      const overview = await api.signups();
      desk = overview.desk;
      signups = overview.signups;
      hours ??= overview.desk.hours;
      const merging = overview.signups.some((signup) => signup.same_name.length > 0);
      if (merging) drivers = withPickNames(await api.drivers());
      loadError = null;
    } catch (problem) {
      loadError = failed(problem);
    }
  }

  $effect(() => poll(load, 5000));

  /** Where the logos of printouts are served (the chosen track profile's
   * too), read again whenever the poster shows; `null` while not known. */
  let printSettings = $state<PrintSettings | null>(null);
  $effect(() => {
    if (!printing) return;
    void loadPrintSettings(api).then((settings) => (printSettings = settings));
  });

  $effect(() => {
    api.displayAddress().then(
      (answer) => (display = answer),
      () => (display = null),
    );
  });

  async function act(work: () => Promise<unknown>, done: string | null) {
    busy = true;
    notice = null;
    try {
      await work();
      if (done) notice = ok(done);
    } catch (problem) {
      notice = fail(failed(problem));
    } finally {
      busy = false;
      await load();
    }
  }

  async function open() {
    if (hours === null || hours < 1 || hours > limits.signup_hours) {
      notice = fail(t('api_error.invalid_signup_hours', limitParams));
      return;
    }
    if (desk?.open) {
      const yes = await confirmDialog(t, t('signup.desk.reopen_question'), {
        confirm: t('signup.desk.reopen'),
        detail: t('signup.desk.reopen_detail'),
      });
      if (!yes) return;
    }
    const chosen = hours;
    await act(() => api.openSignup(chosen), t('signup.desk.opened'));
  }

  async function close() {
    await act(() => api.closeSignup(), t('signup.desk.closed_now'));
  }

  async function decide(signup: Signup, decision: SignupDecision) {
    if (decision.action === 'reject') {
      const yes = await confirmDialog(t, t('signup.list.reject_question', { name: signup.name }), {
        confirm: t('signup.list.reject'),
        danger: true,
      });
      if (!yes) return;
    }
    const done = {
      accept: 'signup.list.accepted',
      merge: 'signup.list.merged',
      reject: 'signup.list.rejected',
    } as const;
    await act(
      () => api.decideSignup(signup.id, decision),
      t(done[decision.action], { name: signup.name }),
    );
  }

  /** The driver to merge with; `null` while several have the name and none
   * is chosen. */
  function mergeTarget(signup: Signup): number | null {
    if (signup.same_name.length === 1) return signup.same_name[0];
    const chosen = Number(mergeWith[signup.id]);
    return signup.same_name.includes(chosen) ? chosen : null;
  }

  function carText(signup: Signup): string {
    if (signup.car.kind === 'none') return t('signup.list.no_car');
    const name = signup.car_name ?? t('signup.list.car_gone');
    return signup.car.kind === 'new' ? t('signup.list.new_car', { name }) : name;
  }

  // The Wi-Fi, for administrators.
  let wifiName = $state('');
  let wifiPassword = $state('');
  let wifiOpen = $state(false);
  const wifiForm = new EditorForm(() => ({ wifiName, wifiPassword, wifiOpen }));

  async function loadWifi() {
    const overview = await api.signups();
    const wifi = overview.desk.wifi;
    wifiName = wifi?.name ?? '';
    wifiPassword = wifi?.password ?? '';
    wifiOpen = wifi !== null && wifi.password === null;
  }

  async function saveWifi() {
    const name = wifiName.trim();
    const saved = await api.setSignupWifi(
      name === '' ? null : { name, password: wifiOpen ? null : wifiPassword },
    );
    desk = saved;
  }

  const stateKey = {
    accepted: 'signup.list.state_accepted',
    rejected: 'signup.list.state_rejected',
    pending: 'signup.list.state_pending',
  } as const;
</script>

<svelte:head>
  {#if printing}
    <!-- Only while the notice is shown: one A4 page, nothing else printed. -->
    {@html `<style>
      @page { size: A4 portrait; margin: 0; }
      @media print {
        html, body { margin: 0 !important; padding: 0 !important; background: #fff !important; }
        main { padding: 0 !important; margin: 0 !important; max-width: none !important; }
      }
    </style>`}
  {/if}
</svelte:head>

{#if printing && desk?.open && desk.key}
  <section class="print-view">
    <div class="no-print buttons">
      <button type="button" onclick={() => (printing = false)}>
        <ArrowLeft />{t('signup.print.back')}
      </button>
      <button type="button" class="primary" onclick={() => window.print()}>
        <Printer />{t('signup.print.print')}
      </button>
    </div>
    <article class="sheet">
      <PrintHeader
        {t}
        logos={printoutLogos(
          printSettings,
          printTrackLogo(printSettings),
          appearance.logo('display', 'light'),
        )}
        screen
      />
      <h1>{t('signup.print.title')}</h1>
      <p class="lead">{t('signup.print.lead')}</p>
      <SignupPoster
        {t}
        key={desk.key}
        base={base.origin}
        wifiName={desk.wifi?.name ?? null}
        wifiPassword={desk.wifi?.password ?? null}
      />
      <p class="until">
        {t('signup.print.until', { when: formatWhen((desk.closes_at ?? 0) * 1000, language) })}
      </p>
    </article>
  </section>
{:else}
  <section class="panel settings signup-desk">
    <h2>
      {t('signup.desk.title')}
      <HelpTip {t} topic={t('signup.desk.title')} text={t('signup.desk.help', limitParams)} />
    </h2>
    {#if loadError}
      <p class="error" role="alert">{loadError}</p>
    {/if}
    {#if desk === null}
      <p class="muted" role="status">{t('state.loading')}</p>
    {:else}
      <p class="desk-state" role="status">
        {#if desk.open && desk.closes_at !== null}
          <strong class="open">{t('signup.desk.open')}</strong>
          {t('signup.desk.open_until', { when: formatWhen(desk.closes_at * 1000, language) })}
        {:else}
          <strong>{t('signup.desk.closed')}</strong>
        {/if}
      </p>
      <div class="desk-actions">
        <label class="hours">
          <span>{t('signup.desk.hours')}</span>
          <input type="number" min="1" max={limits.signup_hours} step="1" bind:value={hours} />
        </label>
        <button type="button" class="primary" disabled={busy} onclick={open}>
          {#if desk.open}<RefreshCw />{t('signup.desk.reopen')}{:else}<CirclePlay />{t(
              'signup.desk.open_action',
            )}{/if}
        </button>
        {#if desk.open}
          <button type="button" disabled={busy} onclick={close}>
            <CircleStop />{t('signup.desk.close')}
          </button>
        {/if}
      </div>
      {#if desk.open && desk.key}
        <CopyField {t} value={signupLink(base.origin, desk.key)} label={t('signup.desk.link')} />
        {#if base.kind === 'unreachable'}
          <p class="warning">{t('signup.desk.unreachable')}</p>
        {/if}
        <SignupPoster {t} key={desk.key} base={base.origin} wifiName={desk.wifi?.name ?? null} />
        <div class="buttons">
          <button type="button" onclick={() => (printing = true)}>
            <Printer />{t('signup.desk.print')}
          </button>
        </div>
        {#if desk.wifi === null}
          <p class="hint">{t('signup.desk.no_wifi')}</p>
        {/if}
      {/if}
      <Notice {notice} />
    {/if}
  </section>

  <section class="panel settings signup-list">
    <h2>{t('signup.list.title')}</h2>
    {#if desk !== null && pending.length === 0}
      <p class="muted">{t('signup.list.none_pending')}</p>
    {/if}
    {#each pending as signup (signup.id)}
      <article class="signup">
        <div class="pictures">
          {#if signup.photo}<img src={signup.photo} alt={signup.name} />{/if}
          {#if signup.car_photo}<img src={signup.car_photo} alt={signup.car_name ?? ''} />{/if}
        </div>
        <div class="facts">
          <strong>{signup.name}</strong>
          {#if signup.spoken_name}
            <span>{t('signup.list.spoken', { name: signup.spoken_name })}</span>
          {/if}
          <span>{carText(signup)}</span>
          <small class="muted">{formatWhen(signup.created_at * 1000, language)}</small>
          {#if signup.same_name.length > 0}
            <span class="warning">{t('signup.list.same_name')}</span>
          {/if}
        </div>
        <div class="buttons">
          <button
            type="button"
            class="primary"
            disabled={busy}
            onclick={() => decide(signup, { action: 'accept' })}
          >
            <Check />{t('signup.list.accept')}
          </button>
          {#if signup.same_name.length > 0}
            {@const target = mergeTarget(signup)}
            {#if signup.same_name.length > 1}
              <select
                aria-label={t('signup.list.merge_with')}
                value={target === null ? '' : String(target)}
                onchange={(event) => (mergeWith[signup.id] = event.currentTarget.value)}
              >
                <option value="" disabled>{t('clash.choose')}</option>
                {#each signup.same_name as id (id)}
                  <option value={String(id)}>{driverName(id)}</option>
                {/each}
              </select>
            {/if}
            <button
              type="button"
              disabled={busy || target === null}
              onclick={() => {
                if (target !== null) void decide(signup, { action: 'merge', driver: target });
              }}
            >
              <Merge />{t('signup.list.merge', {
                name: target === null ? signup.name : driverName(target),
              })}
            </button>
          {/if}
          <button
            type="button"
            disabled={busy}
            onclick={() => decide(signup, { action: 'reject' })}
          >
            <X />{t('signup.list.reject')}
          </button>
        </div>
      </article>
    {/each}

    {#if decided.length > 0}
      <h3 class="subhead">{t('signup.list.decided')}</h3>
      <div class="table-frame compact">
        <table>
          <thead>
            <tr>
              <th>{t('signup.list.name')}</th>
              <th>{t('signup.list.car')}</th>
              <th>{t('signup.list.state')}</th>
              <th>{t('signup.list.when')}</th>
            </tr>
          </thead>
          <tbody>
            {#each decided as signup (signup.id)}
              <tr>
                <td>{signup.name}</td>
                <td>{carText(signup)}</td>
                <td>{t(stateKey[signup.state])}</td>
                <td>{formatWhen(signup.created_at * 1000, language)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>

  {#if can(role, 'manage_settings')}
    <SettingsForm
      {t}
      title={t('signup.wifi.title')}
      help={t('signup.wifi.help')}
      load={loadWifi}
      onsave={saveWifi}
      {failed}
      form={wifiForm}
    >
      <label>
        <span>{t('signup.wifi.name')}</span>
        <input bind:value={wifiName} maxlength={limits.wifi_name_bytes} autocomplete="off" />
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={wifiOpen} />{t('signup.wifi.open')}
      </label>
      {#if !wifiOpen}
        <label>
          <span>{t('signup.wifi.password')}</span>
          <input
            bind:value={wifiPassword}
            maxlength={limits.wifi_password_chars}
            autocomplete="off"
          />
        </label>
      {/if}
    </SettingsForm>
  {/if}
{/if}

<style>
  .desk-state .open {
    color: var(--running-fg);
  }

  .desk-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 8px 12px;
  }

  .hours {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .hours input {
    width: 6em;
  }

  .signup-desk :global(.signup-poster) {
    --poster-code: 200px;
    margin: 12px 0;
  }

  .signup-list {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .signup {
    display: grid;
    grid-template-columns: auto 1fr auto;
    gap: 12px 16px;
    align-items: center;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: 10px;
  }

  .pictures {
    display: flex;
    gap: 8px;
  }

  .pictures img {
    width: 72px;
    height: 72px;
    object-fit: cover;
    border-radius: 8px;
  }

  .facts {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .facts .warning {
    align-self: start;
  }

  @media (max-width: 720px) {
    .signup {
      grid-template-columns: 1fr;
    }
  }

  .print-view {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 16px;
  }

  .sheet {
    width: 210mm;
    height: 297mm;
    box-sizing: border-box;
    padding: 24mm 18mm;
    background: #fff;
    color: #000;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12mm;
    box-shadow: 0 2px 12px rgb(0 0 0 / 30%);
    font-size: 15pt;
    print-color-adjust: exact;
    -webkit-print-color-adjust: exact;
  }

  .sheet h1 {
    margin: 0;
    font-size: 34pt;
    text-align: center;
  }

  .sheet .lead {
    margin: 0;
    text-align: center;
    font-size: 16pt;
  }

  .sheet :global(.signup-poster) {
    --poster-code: 48%;
    --poster-gap: 4%;
  }

  .sheet .until {
    margin: auto 0 0;
    font-size: 12pt;
  }

  @media print {
    .print-view {
      display: block;
    }

    .sheet {
      box-shadow: none;
    }
  }
</style>
