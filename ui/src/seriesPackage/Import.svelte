<script lang="ts">
  // Taking over the package of a series another installation wrote, step by
  // step: the file, who of it is who here (only if somebody is not known),
  // what would change, and what came of it. Where it stands is kept by
  // lib/seriesPackageImport.svelte.ts.
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import Import from '@lucide/svelte/icons/import';
  import { untrack } from 'svelte';
  import EditorPanel from '../EditorPanel.svelte';
  import Steps from '../Steps.svelte';
  import { failureText, type Api, type Series } from '../lib/api';
  import type { Language, Translate } from '../lib/i18n';
  import { discardQuestion, guardLeaving, type LeaveQuestion } from '../lib/leaveGuard';
  import { nothingToDo, sumsOf, type PackageStep } from '../lib/seriesPackage';
  import { PackageImport } from '../lib/seriesPackageImport.svelte';
  import { contentText } from '../lib/seriesPackageTexts';
  import DoneStep from './DoneStep.svelte';
  import FileStep from './FileStep.svelte';
  import MatchStep from './MatchStep.svelte';
  import PreviewStep from './PreviewStep.svelte';

  let {
    api,
    t,
    language,
    from,
    inSetup,
    onseries,
    onback,
    onloginchange,
  }: {
    api: Api;
    t: Translate;
    language: Language;
    /** The series on whose page it was opened. */
    from: Series | null;
    /** `null` while it is not known yet. */
    inSetup: boolean | null;
    /** On to the series taken over. */
    onseries: (id: number) => void;
    onback: () => void;
    onloginchange: () => void;
  } = $props();

  // One for as long as the page shows.
  const work = untrack(() => new PackageImport(api));
  $effect(() => () => work.close());

  let shown = $state<HTMLElement>();
  const next = $derived(work.beside(1));
  const back = $derived(work.beside(-1));
  const content = $derived(work.content);
  const error = $derived(work.error === null ? null : failureText(work.error, t, onloginchange));
  const other = $derived(
    from !== null && content !== null && content.series.here?.id !== from.id ? from.name : null,
  );
  /** From the page of a series it is back to that. */
  const backLabel = $derived(
    from === null ? undefined : t(other === null ? 'series_package.to_series' : 'data_import.back'),
  );
  const nothing = $derived(work.preview !== null && nothingToDo(sumsOf(work.preview)));

  // On to the beginning of what shows now, for the eyes and a screen reader.
  let before: PackageStep | 'done' = 'file';
  $effect(() => {
    const now = work.done === null ? work.step : 'done';
    if (now === before) return;
    before = now;
    shown?.focus({ preventScroll: true });
    window.scrollTo(0, 0);
  });

  const question = (): LeaveQuestion | null =>
    work.sending !== null
      ? {
          text: t('data_import.source.leave'),
          confirm: t('data_import.source.leave_confirm'),
          cancel: t('data_import.source.leave_stay'),
          danger: true,
        }
      : work.dirty
        ? discardQuestion(t)
        : null;
  // Once leaving was confirmed nothing is asked again on the way out.
  $effect(() => guardLeaving({ question, leave: () => work.close() }));
</script>

<EditorPanel {t} title={t('series_package.title')} {backLabel} {onback} wide>
  {#if inSetup === false && work.done === null}
    <p class="warning" role="status">{t('series_package.not_in_setup')}</p>
  {/if}
  {#if work.done === null}
    <Steps
      steps={work.steps.map((id) => ({
        id,
        label: t(`series_package.step.${id}`),
        open: work.canOpen(id),
      }))}
      current={work.step}
      label={t('series_package.steps')}
      onopen={(step) => work.open(step)}
    />
  {/if}
  {#if error}
    <p class="error" role="alert">{error}</p>
  {:else if work.outdated}
    <p class="warning" role="status">{t('api_error.series_package_outdated')}</p>
  {/if}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <section
    class="step"
    bind:this={shown}
    tabindex="-1"
    aria-label={work.done !== null
      ? t('series_package.done')
      : t('data_import.step_of', {
          number: work.steps.indexOf(work.step) + 1,
          total: work.steps.length,
          step: t(`series_package.step.${work.step}`),
        })}
  >
    {#if content !== null && work.done === null}
      <div>
        <p class="series"><strong>{content.series.name}</strong></p>
        <p class="muted">
          {contentText(t, language, content)} ·
          {t(content.series.here ? 'series_package.series_known' : 'series_package.series_new')}
        </p>
      </div>
      {#if other !== null}
        <p class="warning">{t('series_package.other_series', { name: other })}</p>
      {/if}
    {/if}
    <fieldset class="contents" disabled={inSetup !== true}>
      {#if work.done !== null}
        <DoneStep {t} done={work.done} {onseries} />
      {:else if work.step === 'file'}
        <FileStep {t} {language} {work} enabled={inSetup === true} />
      {:else if work.step === 'match'}
        <MatchStep {t} {language} {work} />
      {:else}
        <PreviewStep {t} {language} {work} />
      {/if}
    </fieldset>
  </section>
  {#if work.done === null && !work.importing && content !== null}
    {#if work.step === 'match' && work.problem !== null}
      <p class="warning" role="status">
        {#if work.problem.open > 0}
          {t(`series_package.match.still_open.${work.problem.kind ?? 'mixed'}`, {
            count: work.problem.open,
          })}
        {/if}
        {#if work.problem.twice}{t('series_package.match.twice')}{/if}
      </p>
    {/if}
    <div class="buttons">
      {#if back !== null}
        <button type="button" disabled={work.sending !== null} onclick={() => work.open(back)}>
          <ArrowLeft />{t('data_import.back')}
        </button>
      {/if}
      {#if next !== null}
        <button
          type="button"
          class="primary next"
          disabled={inSetup !== true || !work.canOpen(next)}
          onclick={() => work.open(next)}
        >
          {t('data_import.next')}<ArrowRight />
        </button>
      {:else}
        <button
          type="button"
          class:primary={!nothing}
          disabled={inSetup !== true || !work.ready}
          onclick={() => void work.run()}
        >
          <Import />{t('series_package.start')}
        </button>
      {/if}
    </div>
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

  .step p {
    margin: 0;
  }

  .series {
    overflow-wrap: anywhere;
    font-size: var(--text-lg);
  }

  .next > :global(svg.lucide) {
    margin-inline: 0.4em 0;
  }
</style>
