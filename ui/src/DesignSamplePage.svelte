<script lang="ts">
  // The sample page of the interface (`/design-sample`): the typical
  // pieces of its pages on one page, built from the same global classes
  // and components the real pages use, so that a preview of the interface
  // (PreviewFrame.svelte) shows how a theme looks on them: the header with
  // the logo, state badges and status dots, buttons, a form, tabs, a table
  // of lap times with the best-time colours, messages, cards, a lane choice
  // and links.
  // It shows sample data only, needs no login and acts on nothing. In a
  // preview's frame it shows the theme the page around it sends
  // (lib/preview.ts). The colour scheme comes from its link (`mode`), else
  // from this browser.
  import Logo from './Logo.svelte';
  import IconButton from './IconButton.svelte';
  import StatusDot from './StatusDot.svelte';
  import Steps from './Steps.svelte';
  import Tabs from './Tabs.svelte';
  import { appearance } from './lib/appearance/state.svelte';
  import { translate, type MessageKey, type Params } from './lib/i18n';
  import { browserLanguage, browserScheme, showPageIn } from './lib/look';
  import { listenForThemes } from './lib/preview';
  import type { ColorScheme } from './lib/theme';
  import Download from '@lucide/svelte/icons/download';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Play from '@lucide/svelte/icons/play';

  let { mode }: { mode: ColorScheme | null } = $props();

  const language = browserLanguage();
  const scheme = $derived(mode ?? browserScheme());
  $effect(() => showPageIn(language, scheme));
  $effect(() =>
    listenForThemes('interface', (theme) => appearance.showPreview('interface', theme)),
  );

  const t = (key: MessageKey, params?: Params) => translate(language, key, params);

  type Tab = 'overview' | 'drivers' | 'settings';
  let tab = $state<Tab>('overview');
  const tabs = $derived<{ id: Tab; label: string }[]>([
    { id: 'overview', label: t('preview.sample.tab.overview') },
    { id: 'drivers', label: t('preview.sample.tab.drivers') },
    { id: 'settings', label: t('preview.sample.tab.settings') },
  ]);

  /** Sample lap times, with a lane colour each, as tracks often have them. */
  const rows = [
    { lane: '#ef4444', driver: 'Alex', laps: 42, best: '6.812', last: '6.954', look: 'fastest' },
    { lane: '#3b82f6', driver: 'Sam', laps: 41, best: '6.905', last: '6.905', look: 'personal' },
    { lane: '#22c55e', driver: 'Robin', laps: 41, best: '6.990', last: '7.402', look: 'slower' },
    { lane: '#eab308', driver: 'Kim', laps: 39, best: '7.118', last: '7.250', look: '' },
  ];

  const nothing = () => {};
</script>

<svelte:head>
  <title>SlotPilot · {t('preview.sample.title')}</title>
</svelte:head>

<main>
  <header>
    <Logo />
    <div class="mode">{t('preview.sample.track')}</div>
    <span class="state-badge running">{t('preview.sample.running')}</span>
    <span class="state-badge paused">{t('preview.sample.paused')}</span>
    <span class="dots">
      <StatusDot level="ok" label={t('preview.sample.connected')} />
      <StatusDot level="warn" label={t('preview.sample.waiting')} />
      <StatusDot level="error" label={t('preview.sample.lost')} />
      <StatusDot level="off" label={t('preview.sample.off')} />
    </span>
    <span class="clock">12:34</span>
  </header>

  <div class="columns">
    <section class="panel">
      <h2>{t('preview.sample.buttons')}</h2>
      <div class="buttons">
        <button type="button" class="primary" onclick={nothing}>
          <Play />{t('preview.sample.start')}
        </button>
        <button type="button" onclick={nothing}>{t('preview.sample.cancel')}</button>
        <button type="button" class="danger" onclick={nothing}>
          {t('preview.sample.delete')}
        </button>
        <button type="button" disabled>{t('preview.sample.disabled')}</button>
      </div>
      <div class="buttons">
        <button type="button" class="small" onclick={nothing}>{t('preview.sample.small')}</button>
        <IconButton icon={Pencil} label={t('preview.sample.edit')} onclick={nothing} />
        <IconButton icon={Download} label={t('preview.sample.export')} onclick={nothing} />
        <a class="button" href="#sample-links">{t('preview.sample.link_button')}</a>
      </div>
      <p id="sample-links">
        <a href="#sample-links">{t('preview.sample.link')}</a> ·
        <span class="muted">{t('preview.sample.muted')}</span> ·
        <code>slotpilot-neon</code>
      </p>
    </section>

    <form class="panel form" onsubmit={(event) => event.preventDefault()}>
      <h2>{t('preview.sample.form')}</h2>
      <label>
        <span>{t('preview.sample.name')}</span>
        <input value={t('preview.sample.name_value')} />
      </label>
      <div class="pair">
        <label>
          <span>{t('preview.sample.laps')}</span>
          <input value="4O" aria-invalid="true" aria-describedby="sample-laps-error" />
        </label>
        <label>
          <span>{t('preview.sample.profile')}</span>
          <select>
            <option>{t('preview.sample.profile_sprint')}</option>
            <option>{t('preview.sample.profile_endurance')}</option>
          </select>
        </label>
      </div>
      <p class="error" id="sample-laps-error">{t('preview.sample.laps_error')}</p>
      <label class="check">
        <input type="checkbox" checked />
        {t('preview.sample.fuel')}
      </label>
      <p class="hint">{t('preview.sample.hint')}</p>
    </form>
  </div>

  <section class="panel wide">
    <Steps
      steps={tabs.map((step, index) => ({ ...step, open: index < 2 }))}
      current="drivers"
      label={t('preview.sample.steps')}
      onopen={nothing}
    />
    <Tabs {tabs} bind:selected={tab} label={t('preview.sample.tabs')} id="sample">
      <div class="table-frame">
        <table>
          <caption>{t('preview.sample.table')}</caption>
          <thead>
            <tr>
              <th class="num">{t('preview.sample.position')}</th>
              <th>{t('preview.sample.driver')}</th>
              <th class="num">{t('preview.sample.laps')}</th>
              <th class="num">{t('preview.sample.best')}</th>
              <th class="num">{t('preview.sample.last')}</th>
            </tr>
          </thead>
          <tbody>
            {#each rows as row, index (row.driver)}
              <tr>
                <td class="num">{index + 1}</td>
                <td>
                  <span class="lane-dot" style:--lane-color={row.lane}></span>
                  {row.driver}
                </td>
                <td class="num">{row.laps}</td>
                <td class="num" class:fastest={row.look === 'fastest'}>{row.best}</td>
                <td
                  class="num"
                  class:personal={row.look === 'personal'}
                  class:slower={row.look === 'slower'}
                >
                  {row.last}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </Tabs>
  </section>

  <div class="columns">
    <section class="panel">
      <h2>{t('preview.sample.messages')}</h2>
      <p class="success" role="status">{t('preview.sample.success')}</p>
      <p class="error" role="alert">{t('preview.sample.error')}</p>
      <p class="warning">{t('preview.sample.warning')}</p>
    </section>

    <section class="panel">
      <div class="panel-head">
        <h2>{t('preview.sample.card')}</h2>
        <span class="muted">{t('preview.sample.muted')}</span>
      </div>
      <dl class="facts">
        <dt>{t('preview.sample.track_label')}</dt>
        <dd>{t('preview.sample.track_value')}</dd>
        <dt>{t('preview.sample.state')}</dt>
        <dd><span class="state-badge running">{t('preview.sample.running')}</span></dd>
      </dl>
      <fieldset>
        <legend>{t('preview.sample.group')}</legend>
        <label class="check">
          <input type="radio" name="sample-choice" checked />
          {t('preview.sample.profile_sprint')}
        </label>
        <label class="check">
          <input type="radio" name="sample-choice" />
          {t('preview.sample.profile_endurance')}
        </label>
      </fieldset>
      <fieldset>
        <legend>{t('preview.sample.lanes')}</legend>
        {#each rows as row, index (row.driver)}
          <label class="check" style:--lane-color={row.lane}>
            <input type="checkbox" checked={index < 2} />
            <span class="lane-swatch">{index + 1}</span>
            {row.driver}
          </label>
        {/each}
      </fieldset>
    </section>
  </div>
</main>

<style>
  main {
    max-width: 1100px;
    margin: 0 auto;
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 24px;
  }

  header {
    display: flex;
    align-items: center;
    gap: 20px;
    flex-wrap: wrap;
  }

  .mode {
    color: var(--muted);
    font-size: var(--text-xl);
  }

  .dots {
    display: inline-flex;
    gap: 8px;
  }

  .clock {
    margin-inline-start: auto;
    font-size: 40px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .columns {
    display: flex;
    flex-wrap: wrap;
    gap: 24px;
  }

  .columns > .panel {
    flex: 1 1 360px;
  }

  td.fastest {
    color: var(--fastest);
    font-weight: 700;
  }

  td.personal {
    color: var(--personal-best);
    font-weight: 700;
  }

  td.slower {
    color: var(--slower);
  }
</style>
