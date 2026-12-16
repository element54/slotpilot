<script lang="ts">
  // The frame of every settings page: the heading (with a help button if
  // given), the settings loaded once with "Loading …" until then, the
  // fields disabled while loading or saving, one Save that takes no second
  // click while it runs, and the outcome below it (Notice.svelte). All
  // settings pages are one width (`.panel.settings`; `wide` for one with
  // tables). Leaving with unsaved changes asks first, as in an editor
  // (lib/leaveGuard.ts).
  import type { Snippet } from 'svelte';
  import { untrack } from 'svelte';
  import HelpTip from './HelpTip.svelte';
  import Notice from './Notice.svelte';
  import { EditorForm } from './lib/editorForm.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { discardQuestion, guardLeaving } from './lib/leaveGuard';
  import { fail, type Outcome } from './lib/notice';
  import { saveResult, type SaveAnswer } from './lib/settingsForm';
  import Check from '@lucide/svelte/icons/check';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    title: string;
    /** The heading's help text. */
    help?: string;
    /** A part of another page: an h3 instead of an h2. */
    sub?: boolean;
    /** Reads the settings into the page's fields; throws if it cannot. */
    load: () => Promise<unknown>;
    /** Saves the fields (see `SaveAnswer`); throws if the service refuses. */
    onsave: () => Promise<SaveAnswer> | SaveAnswer;
    /** The text of what was thrown. */
    failed: (problem: unknown) => string;
    /** What the fields hold, for unsaved changes. */
    form?: EditorForm;
    /** Save is held back (a field not valid). */
    saveDisabled?: boolean;
    /** Save and the outcome are shown (a tab that acts at once has none). */
    saves?: boolean;
    /** As wide as the page (tables). */
    wide?: boolean;
    /** The outcome shown; the page may set one of its own. */
    notice?: Outcome | null;
    children: Snippet;
  }

  let {
    t,
    title,
    help,
    sub = false,
    load,
    onsave,
    failed,
    form,
    saveDisabled = false,
    saves = true,
    wide = false,
    notice = $bindable(null),
    children,
  }: Props = $props();

  /** Stands in for a page that keeps no form state of its own. */
  const own = new EditorForm(() => null);
  const editing = $derived(form ?? own);
  let loaded = $state(false);

  $effect(() =>
    untrack(() => {
      void (async () => {
        try {
          await load();
          loaded = true;
          await form?.filled();
        } catch (problem) {
          notice = fail(failed(problem));
        }
      })();
    }),
  );

  $effect(() =>
    guardLeaving({
      question: () => (loaded && form?.dirty ? discardQuestion(t) : null),
      leave: () => form?.giveUp(),
    }),
  );

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    await editing.save(async () => {
      notice = null;
      try {
        const result = saveResult(await onsave(), t('settings.saved'));
        notice = result.notice;
        return result.saved;
      } catch (problem) {
        notice = fail(failed(problem));
        return false;
      }
    });
  }
</script>

<form class="panel settings" class:wide onsubmit={submit}>
  <svelte:element this={sub ? 'h3' : 'h2'} class="settings-title">
    {title}{#if help}<HelpTip {t} text={help} />{/if}
  </svelte:element>
  {#if !loaded && notice === null}
    <p class="muted" role="status">{t('state.loading')}</p>
  {/if}
  <fieldset class="settings-fields" disabled={!loaded || editing.saving}>
    {@render children()}
  </fieldset>
  <Notice {notice} />
  {#if saves}
    <div class="buttons">
      <button class="primary" type="submit" disabled={!loaded || editing.saving || saveDisabled}>
        <Check />{editing.saving ? t('editor.saving') : t('action.save')}
      </button>
    </div>
  {/if}
</form>

<style>
  .settings-title {
    margin: 0;
  }

  /* Only there to disable the fields; laid out as the panel. */
  .settings-fields {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: 0;
    padding: 0;
    border: none;
  }
</style>
