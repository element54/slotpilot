<script lang="ts">
  // Race control's panel of a race evening: in setup without one, the form
  // that begins an evening from a template; while one is open, what comes
  // next, its plan with skipping and repeating each section, finishing it
  // and the link to its overview. Everyone sees the plan; only race control
  // and administrators get the buttons. In setup's layout (`setup`) it is
  // small: as wide as its column, the plan folded.
  import HelpTip from './HelpTip.svelte';

  import { failureText, type Api, type EveningTemplate, type Role } from './lib/api';
  import { confirmDialog } from './lib/confirm';
  import {
    mayRepeat,
    maySkip,
    missingSections,
    nextSectionText,
    planOf,
    sectionTitle,
    type SnapshotEvening,
  } from './lib/evening';
  import type { MessageKey, Params } from './lib/i18n';
  import { limits } from './lib/limits';
  import { pageUrl } from './lib/menu';
  import { can } from './lib/permissions';
  import type { RaceStatus } from './lib/protocol';
  import IconButton from './IconButton.svelte';
  import Flag from '@lucide/svelte/icons/flag';
  import MoonStar from '@lucide/svelte/icons/moon-star';
  import Play from '@lucide/svelte/icons/play';
  import Repeat from '@lucide/svelte/icons/repeat';
  import SkipForward from '@lucide/svelte/icons/skip-forward';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    role: Role | null;
    evening: SnapshotEvening | null;
    raceState: RaceStatus;
    /** Whether a run may begin from setup now (no countdown, no recovery). */
    inSetup: boolean;
    /** Shown in setup's layout. */
    setup?: boolean;
    onloginchange: () => void;
  }

  let { api, t, role, evening, raceState, inSetup, setup = false, onloginchange }: Props = $props();

  const mayManage = $derived(can(role, 'manage_evenings'));

  let templates = $state<EveningTemplate[]>([]);
  let template = $state('');
  let name = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);

  $effect(() => {
    if (!mayManage || evening !== null || !inSetup) return;
    api.eveningTemplates().then(
      (found) => {
        templates = found;
        if (!found.some((each) => String(each.id) === template)) {
          template = found.length > 0 ? String(found[0].id) : '';
        }
      },
      () => (templates = []),
    );
  });

  async function run(work: () => Promise<unknown>) {
    error = null;
    busy = true;
    try {
      await work();
    } catch (problem) {
      error = failureText(problem, t, onloginchange);
    } finally {
      busy = false;
    }
  }

  function begin(event: SubmitEvent) {
    event.preventDefault();
    if (template === '') return;
    const chosen = Number(template);
    const typed = name.trim();
    void run(async () => {
      await api.startEvening(chosen, typed === '' ? null : typed);
      name = '';
    });
  }

  async function finish() {
    if (evening === null) return;
    const { id } = evening;
    const missing = missingSections(evening.sections)
      .map((index) => sectionTitle(evening!.sections[index], index, t))
      .join(', ');
    const question =
      missing === ''
        ? t('evening.confirm_finish', { name: evening.name })
        : t('evening.confirm_finish_missing', { name: evening.name, sections: missing });
    if (!(await confirmDialog(t, question, { confirm: t('evening.finish') }))) return;
    void run(() => api.finishEvening(id));
  }

  const plan = $derived(evening === null ? [] : planOf(evening, t));
  const live = $derived(raceState === 'running' || raceState === 'paused');
</script>

{#snippet steps(current: SnapshotEvening)}
  <ol class="plan">
    {#each plan as step (step.index)}
      <li class:next={step.next} class:running={step.running}>
        <span class="name">{step.title}</span>
        <span class="state-badge" class:muted={step.status !== 'done' && !step.running}>
          {step.running ? t('evening.running') : t(`evening.status.${step.status}`)}
        </span>
        {#if mayManage}
          <span class="row-actions">
            {#if maySkip(current, step.index, step.status)}
              <IconButton
                icon={SkipForward}
                label={t('evening.skip')}
                disabled={busy}
                onclick={() => run(() => api.skipEveningSection(current.id, step.index))}
              />
            {/if}
            {#if mayRepeat(current, step.index, step.status)}
              <IconButton
                icon={Repeat}
                label={t('evening.repeat')}
                disabled={busy}
                onclick={() => run(() => api.repeatEveningSection(current.id, step.index))}
              />
            {/if}
          </span>
        {/if}
      </li>
    {/each}
  </ol>
{/snippet}

{#if evening !== null}
  <section class="panel evening" class:wide={setup}>
    <h2 class="section-head">
      <MoonStar />
      <a href={pageUrl('evenings', { kind: 'view', id: String(evening.id) })}>
        {evening.name}
      </a>{#if mayManage && inSetup}<HelpTip {t} text={t('evening.setup_hint')} />{/if}
    </h2>
    {#if !live}
      <p class="next">{nextSectionText(evening, t)}</p>
    {/if}
    {#if setup}
      <details class="fold">
        <summary>{t('evening.plan')}</summary>
        {@render steps(evening)}
      </details>
    {:else}
      {@render steps(evening)}
    {/if}
    {#if mayManage}
      <div class="buttons">
        <button onclick={finish} disabled={busy || evening.running !== null}>
          <Flag />{t('evening.finish')}
        </button>
      </div>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </section>
{:else if mayManage && inSetup}
  <form class="panel evening form" class:wide={setup} onsubmit={begin}>
    <h2 class="section-head">
      <MoonStar />{t('evening.begin')}{#if templates.length > 0}<HelpTip
          {t}
          text={t('evening.begin_hint')}
        />{/if}
    </h2>
    {#if templates.length === 0}
      <p class="hint">
        <a href={pageUrl('evenings')}>{t('evening.no_templates_hint')}</a>
      </p>
    {:else}
      <label>
        <span>{t('evening.template_pick')}</span>
        <select bind:value={template}>
          {#each templates as each (each.id)}
            <option value={String(each.id)}>{each.name}</option>
          {/each}
        </select>
      </label>
      <div class="with-button">
        <label>
          <span>{t('evening.name_optional')}</span>
          <input bind:value={name} maxlength={limits.evening_name_chars} autocomplete="off" />
        </label>
        <button type="submit" disabled={busy || template === ''}>
          <Play />{t('evening.begin_short')}
        </button>
      </div>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </form>
{/if}

<style>
  .evening:not(.wide) {
    margin-block: 0.75rem;
  }

  summary {
    font-weight: 600;
  }

  .section-head {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .section-head a {
    color: inherit;
  }

  .next {
    font-weight: 700;
    font-size: 1.1em;
  }

  .plan {
    margin: 0;
    padding-left: 1.5em;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .plan li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }

  /* In a narrow column a long title wraps, not the buttons below it. */
  .wide .plan {
    padding-left: 0;
  }

  .wide .plan li {
    flex-wrap: nowrap;
    font-size: inherit;
  }

  .wide .plan .name {
    flex: 1;
    min-width: 0;
  }

  .wide .plan .state-badge {
    font-size: var(--text-sm);
  }

  .plan li.next .name,
  .plan li.running .name {
    font-weight: 700;
    color: var(--accent);
  }
</style>
