<script lang="ts">
  // The third step of a data import: what of the source to take. Kinds and
  // period for every format; drivers and single races where it has a
  // preview. The numbers are the service's own trial of the import.
  import HelpTip from '../HelpTip.svelte';
  import IconButton from '../IconButton.svelte';
  import PickBox from '../PickBox.svelte';
  import type { DataImportKind } from '../lib/api';
  import { kindsOffered } from '../lib/dataImport';
  import { notTakenTexts, warningTexts } from '../lib/dataImportTexts';
  import type { ImportWizard } from '../lib/dataImportWizard.svelte';
  import { formatDate } from '../lib/format';
  import type { Language, Translate } from '../lib/i18n';
  import X from '@lucide/svelte/icons/x';
  import RaceChoice from './RaceChoice.svelte';
  import ReportTable from './ReportTable.svelte';

  let { t, language, wizard }: { t: Translate; language: Language; wizard: ImportWizard } =
    $props();

  const id = $props.id();
  const draft = $derived(wizard.draft);
  const content = $derived(wizard.content);
  const names = $derived(new Map(content?.names.map((name) => [name.key, name.name])));
  const more = $derived(
    (content?.names ?? [])
      .filter((name) => !draft.drivers.includes(name.key) && name.starts + name.laps > 0)
      .map((name) => ({ value: name.key, text: name.name }))
      .sort((a, b) => a.text.localeCompare(b.text, language)),
  );
  const warnings = $derived(content ? warningTexts(t, content) : []);
  const notTaken = $derived(content ? notTakenTexts(t, content) : []);
  const kinds = $derived(wizard.format ? kindsOffered(wizard.format) : []);

  const setKind = (kind: DataImportKind, on: boolean) =>
    wizard.choose({
      kinds: on ? [...draft.kinds, kind] : draft.kinds.filter((each) => each !== kind),
    });
</script>

<section>
  <h3>{t('data_import.choice.kinds')}</h3>
  {#if content}
    {#if content.first_day && content.last_day}
      <p>
        {t('data_import.choice.found', {
          from: formatDate(content.first_day, language),
          to: formatDate(content.last_day, language),
        })}
        <span class="muted">{t('data_import.choice.zone', { zone: content.zone })}</span>
        <span class="muted" role="status">
          {wizard.previewing ? t('data_import.choice.updating') : ''}
        </span>
      </p>
    {/if}
    <ReportTable
      {t}
      {language}
      {kinds}
      report={wizard.preview?.report ?? null}
      chosen={draft.kinds}
      onkind={setKind}
      stale={wizard.previewing}
      label={t('data_import.choice.kinds')}
    />
  {:else}
    {#each kinds as kind (kind)}
      <label class="check">
        <input
          type="checkbox"
          checked={draft.kinds.includes(kind)}
          onchange={(event) => setKind(kind, event.currentTarget.checked)}
        />
        <span>{t(`data_import.kind.${kind}`)}</span>
      </label>
    {/each}
  {/if}
</section>

<fieldset>
  <legend class="with-help">
    {t('data_import.period')}
    <HelpTip {t} topic={t('data_import.period')} text={t('data_import.choice.period_help')} />
  </legend>
  <div class="pair">
    <label>
      <span>{t('data_import.period.from')}</span>
      <input
        type="date"
        value={draft.from}
        min={content?.first_day}
        max={content?.last_day}
        onchange={(event) => wizard.choose({ from: event.currentTarget.value })}
      />
    </label>
    <label>
      <span>{t('data_import.period.to')}</span>
      <input
        type="date"
        value={draft.to}
        min={content?.first_day}
        max={content?.last_day}
        onchange={(event) => wizard.choose({ to: event.currentTarget.value })}
      />
    </label>
  </div>
</fieldset>

{#if content}
  <div class="labelled">
    <span class="with-help">
      <label for="{id}-driver">{t('data_import.choice.drivers')}</label>
      <HelpTip
        {t}
        topic={t('data_import.choice.drivers')}
        text={t('data_import.choice.drivers_help')}
      />
    </span>
    {#if draft.drivers.length > 0}
      <ul class="picked">
        {#each draft.drivers as key (key)}
          <li>
            {names.get(key)}
            <IconButton
              icon={X}
              label={t('data_import.choice.remove_driver', { name: names.get(key) ?? '' })}
              onclick={() =>
                wizard.choose({ drivers: draft.drivers.filter((each) => each !== key) })}
            />
          </li>
        {/each}
      </ul>
    {/if}
    <div class="add">
      <PickBox
        {t}
        id="{id}-driver"
        value=""
        entries={more}
        label={t('data_import.choice.drivers')}
        placeholder={t('data_import.choice.add_driver')}
        resets
        onchange={(key) => wizard.choose({ drivers: [...draft.drivers, key] })}
      />
    </div>
  </div>

  {#if draft.kinds.includes('races') && wizard.preview}
    <section>
      <h3>{t('data_import.races.title')}</h3>
      <RaceChoice
        {t}
        {language}
        races={wizard.preview.races}
        {names}
        {draft}
        onchoose={(change) => wizard.choose(change)}
      />
    </section>
  {/if}

  {#if warnings.length > 0}
    <details class="fold">
      <summary>{t('data_import.warnings')} ({warnings.length})</summary>
      <ul>
        {#each warnings as text, index (index)}
          <li>{text}</li>
        {/each}
      </ul>
    </details>
  {/if}
  {#if notTaken.length > 0}
    <p class="muted">{t('data_import.not_taken')}: {notTaken.join(' · ')}</p>
  {/if}
{/if}

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  h3 {
    margin: 4px 0 0;
  }

  .pair {
    max-width: 420px;
  }

  .pair {
    flex-wrap: wrap;
  }

  .pair label {
    flex: 1 1 150px;
    min-width: 0;
  }

  .pair input {
    box-sizing: border-box;
    width: 100%;
  }

  .add {
    max-width: 380px;
  }

  .picked {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .picked li {
    display: flex;
    align-items: center;
    gap: 6px;
    padding-left: 12px;
    border: 1px solid var(--border);
    border-radius: 10px;
  }

  .picked li :global(button) {
    border: none;
  }

  details ul {
    margin: 0;
    padding-left: 24px;
  }

  li {
    overflow-wrap: anywhere;
  }
</style>
