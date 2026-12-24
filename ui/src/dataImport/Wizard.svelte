<script lang="ts">
  // The dialog of a data import, step by step: format, files, choice,
  // mapping, import (lib/dataImportWizard.svelte.ts keeps where it is).
  // Every step done can be opened again without sending the files again.
  import EditorPanel from '../EditorPanel.svelte';
  import Steps from '../Steps.svelte';
  import type { Api, Driver, SourceFormat, Team } from '../lib/api';
  import { importFailureText } from '../lib/dataImportTexts';
  import type { ImportWizard } from '../lib/dataImportWizard.svelte';
  import { withPickNames } from '../lib/driverNames';
  import type { Language, Translate } from '../lib/i18n';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import Import from '@lucide/svelte/icons/import';
  import ChoiceStep from './ChoiceStep.svelte';
  import FormatStep from './FormatStep.svelte';
  import NamesStep from './NamesStep.svelte';
  import SourceStep from './SourceStep.svelte';
  import SummaryStep from './SummaryStep.svelte';

  let {
    api,
    t,
    language,
    wizard,
    inSetup,
    onclose,
    onloginchange,
  }: {
    api: Api;
    t: Translate;
    language: Language;
    wizard: ImportWizard;
    /** `null` while it is not known yet. */
    inSetup: boolean | null;
    onclose: () => void;
    onloginchange: () => void;
  } = $props();

  let drivers = $state.raw<Driver[]>([]);
  let teams = $state.raw<Team[]>([]);
  let tracks = $state.raw<{ id: string; name: string }[]>([]);
  let content = $state<HTMLElement>();

  const step = $derived(wizard.draft.step);
  const next = $derived(wizard.beside(1));
  const back = $derived(wizard.beside(-1));
  const number = $derived(wizard.steps.indexOf(step) + 1);

  // The service takes and reads files in setup only.
  let begun = false;
  $effect(() => {
    if (inSetup !== true || begun) return;
    begun = true;
    void wizard.load();
    void Promise.all([api.drivers(), api.teams(), api.tracks()]).then(
      ([ownDrivers, ownTeams, ownTracks]) => {
        drivers = withPickNames(ownDrivers, language);
        teams = ownTeams;
        tracks = ownTracks.map(({ id, profile }) => ({ id, name: profile.name }));
      },
      (error: unknown) => (wizard.error = error),
    );
  });

  // What the service refuses for the login also asks for it again.
  const error = $derived(
    wizard.error === null ? null : importFailureText(wizard.error, t, onloginchange),
  );

  function open(to: typeof step | null) {
    if (to === null) return;
    wizard.open(to);
    // On to the new step's beginning, for the eyes and a screen reader.
    content?.focus();
    content?.scrollIntoView({ block: 'nearest' });
  }

  const guard = () =>
    wizard.sending === null
      ? null
      : {
          text: t('data_import.source.leave'),
          confirm: t('data_import.source.leave_confirm'),
          cancel: t('data_import.source.leave_stay'),
          danger: true,
        };

  async function again(format: SourceFormat) {
    await wizard.startOver(format);
    if (wizard.draft.upload === null && wizard.check !== null) await wizard.send();
  }
</script>

<EditorPanel {t} title={t('data_import.wizard')} onback={onclose} {guard} wide>
  {#if inSetup === false}
    <p class="warning" role="status">{t('data_import.not_in_setup')}</p>
  {/if}
  {#if inSetup === null || (wizard.formats === null && error === null && inSetup)}
    <p class="muted" role="status">{t('state.loading')}</p>
  {:else if inSetup || wizard.formats !== null}
    {#if wizard.made === null}
      <Steps
        steps={wizard.steps.map((id) => ({
          id,
          label: t(`data_import.step.${id}`),
          open: wizard.canOpen(id),
        }))}
        current={step}
        label={t('data_import.steps')}
        onopen={open}
      />
    {/if}
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <section
      class="step"
      bind:this={content}
      tabindex="-1"
      aria-label={t('data_import.step_of', {
        number,
        total: wizard.steps.length,
        step: t(`data_import.step.${step}`),
      })}
    >
      <fieldset class="contents" disabled={!inSetup}>
        {#if wizard.made !== null || wizard.progress !== null}
          <SummaryStep {t} {language} {wizard} {onclose} onagain={again} />
        {:else if step === 'format'}
          <FormatStep
            {t}
            formats={wizard.formats ?? []}
            chosen={wizard.draft.format}
            onchoose={(format) => void wizard.setFormat(format)}
          />
        {:else if step === 'source'}
          <SourceStep {t} {language} {wizard} />
        {:else if step === 'choice'}
          <ChoiceStep {t} {language} {wizard} />
        {:else if step === 'names'}
          <NamesStep {t} {language} {wizard} {drivers} {teams} {tracks} />
        {:else}
          <SummaryStep {t} {language} {wizard} {onclose} onagain={again} />
        {/if}
      </fieldset>
    </section>
    {#if wizard.made === null && wizard.progress === null}
      {#if wizard.problem !== null && wizard.content !== null && step !== 'format' && step !== 'source'}
        <p class="warning" role="status">{t(`data_import.problem.${wizard.problem}`)}</p>
      {/if}
      <div class="buttons">
        {#if back !== null}
          <button type="button" disabled={wizard.sending !== null} onclick={() => open(back)}>
            <ArrowLeft />{t('data_import.back')}
          </button>
        {/if}
        {#if next !== null}
          <button
            type="button"
            class="primary"
            disabled={!inSetup || !wizard.canOpen(next)}
            onclick={() => open(next)}
          >
            {t('data_import.next')}<ArrowRight />
          </button>
        {:else}
          <button
            type="button"
            class="primary"
            disabled={!inSetup || !wizard.ready}
            onclick={() => void wizard.run()}
          >
            {t('data_import.summary.start')}<Import />
          </button>
        {/if}
      </div>
    {/if}
  {/if}
</EditorPanel>

<style>
  .step {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
    outline: none;
  }

  .buttons .primary > :global(svg.lucide) {
    margin-inline: 0.4em 0;
  }
</style>
