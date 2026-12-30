<script lang="ts">
  // Race control's panel of the race day under way: what is driven now or
  // comes next, its plan with skipping and repeating each section,
  // finishing it early, and what keeps it from counting as planned.
  // Everyone sees the plan; only race control and administrators get the
  // buttons. It is small: as wide as its column, a long plan folded. The
  // step from one section to the next is one of race control's commands
  // (RaceCommands.svelte).
  import HelpTip from './HelpTip.svelte';

  import { failureText, type Api, type Role } from './lib/api';
  import { confirmDialog } from './lib/confirm';
  import {
    dayStep,
    mayRepeat,
    maySkip,
    missingSections,
    nextSectionText,
    planOf,
    sectionTitle,
    type SnapshotEvening,
  } from './lib/evening';
  import type { MessageKey, Params } from './lib/i18n';
  import { dayUrl } from './lib/menu';
  import { eveningName, offProblems, otherTrack } from './lib/raceDay';
  import { can } from './lib/permissions';
  import type { Snapshot, Status } from './lib/protocol';
  import IconButton from './IconButton.svelte';
  import Flag from '@lucide/svelte/icons/flag';
  import CalendarDays from '@lucide/svelte/icons/calendar-days';
  import Repeat from '@lucide/svelte/icons/repeat';
  import SkipForward from '@lucide/svelte/icons/skip-forward';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    role: Role | null;
    evening: SnapshotEvening;
    snapshot: Snapshot;
    status: Status | null;
    onloginchange: () => void;
  }

  let { api, t, role, evening, snapshot, status, onloginchange }: Props = $props();

  /** The sections a plan shows at once; a longer one is folded. */
  const SHORT_PLAN = 6;

  const mayManage = $derived(can(role, 'manage_evenings'));

  let error = $state<string | null>(null);
  let busy = $state(false);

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

  async function finish() {
    const { id } = evening;
    const missing = missingSections(evening.sections)
      .map((index) => sectionTitle(evening.sections[index], index, t))
      .join(', ');
    const question =
      missing === ''
        ? t('evening.confirm_finish', { name: eveningName(evening, t) })
        : t('evening.confirm_finish_missing', { name: eveningName(evening, t), sections: missing });
    if (!(await confirmDialog(t, question, { confirm: t('evening.finish') }))) return;
    void run(() => api.finishEvening(id));
  }

  const plan = $derived(planOf(evening, t));
  const now = $derived(plan.find((step) => step.running));
  const driven = $derived(plan.filter((step) => step.status === 'done').length);
  const trackName = (id: string) =>
    status?.profiles.tracks.find((track) => track.id === id)?.name ?? id;
  const elsewhere = $derived(otherTrack(snapshot, trackName, t));
</script>

<section class="panel wide evening">
  <h2 class="section-head">
    <CalendarDays />
    <a class="alone" href={dayUrl(evening.id)}>
      {eveningName(evening, t)}
    </a>{#if mayManage && snapshot.state === 'setup'}<HelpTip
        {t}
        text={t('evening.setup_hint')}
      />{/if}
  </h2>
  <p class="next">
    {now ? t('evening.now', { section: now.title }) : nextSectionText(evening, t)}
  </p>
  {#if mayManage}
    {#each offProblems(evening, t) as problem (problem)}
      <p class="error" role="alert">{problem}</p>
    {/each}
  {/if}
  {#if elsewhere}<p class="hint" role="status">{elsewhere}</p>{/if}
  <details class="fold" open={plan.length <= SHORT_PLAN}>
    <summary>
      {t('evening.plan')}
      <span class="muted">{t('evening.progress', { done: driven, all: plan.length })}</span>
    </summary>
    <ol class="plan">
      {#each plan as step (step.index)}
        <li class:next={step.next} class:running={step.running}>
          <span class="name">{step.title}</span>
          <span class="state-badge" class:muted={step.status !== 'done' && !step.running}>
            {step.running ? t('evening.running') : t(`evening.status.${step.status}`)}
          </span>
          {#if mayManage}
            <span class="row-actions">
              {#if maySkip(evening, step.index, step.status)}
                <IconButton
                  icon={SkipForward}
                  label={t('evening.skip')}
                  disabled={busy}
                  onclick={() => run(() => api.skipEveningSection(evening.id, step.index))}
                />
              {/if}
              {#if mayRepeat(evening, step.index, step.status)}
                <IconButton
                  icon={Repeat}
                  label={t('evening.repeat')}
                  disabled={busy}
                  onclick={() => run(() => api.repeatEveningSection(evening.id, step.index))}
                />
              {/if}
            </span>
          {/if}
        </li>
      {/each}
    </ol>
  </details>
  <!-- With the last result on show the command bar closes the day. -->
  {#if mayManage && dayStep(snapshot) !== 'close'}
    <div class="buttons">
      <button onclick={finish} disabled={busy || evening.running !== null}>
        <Flag />{t(evening.current === null ? 'evening.finish' : 'evening.finish_early')}
      </button>
    </div>
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</section>

<style>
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

  summary .muted {
    font-weight: 400;
  }

  .next {
    font-weight: 700;
    font-size: 1.1em;
  }

  .plan {
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  /* In the narrow column a long title wraps, not the buttons below it. */
  .plan li {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: inherit;
  }

  .plan .name {
    flex: 1;
    min-width: 0;
  }

  .plan .state-badge {
    font-size: var(--text-sm);
  }

  .plan li.next .name,
  .plan li.running .name {
    font-weight: 700;
    color: var(--accent);
  }
</style>
