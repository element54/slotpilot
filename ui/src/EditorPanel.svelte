<script lang="ts">
  // The frame of every editor and detail view of a list page: a head with
  // the back button and the heading, the content, and for a form a footer
  // with Save and Cancel. Back and Cancel ask before unsaved changes are
  // lost, and so does the app while the frame is shown (lib/leaveGuard.ts);
  // Save takes no second click while it runs (lib/editorForm.svelte.ts),
  // and the fields take nothing meanwhile.
  import type { Snippet } from 'svelte';
  import { untrack } from 'svelte';
  import { confirmLeaving } from './lib/confirm';
  import { EditorForm } from './lib/editorForm.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import type { LucideIcon } from './lib/icons';
  import { discardQuestion, guardLeaving, type LeaveQuestion } from './lib/leaveGuard';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Check from '@lucide/svelte/icons/check';
  import X from '@lucide/svelte/icons/x';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    title: string;
    /** Back where the editor came from, once leaving is fine. */
    onback: () => void;
    /** The back button's text; by default "Back to the list". */
    backLabel?: string;
    /** The form's state: what it holds, whether it is being saved. */
    form?: EditorForm;
    /** Saves the form; true if it did. With it, the frame is a form with
     * Save and Cancel. */
    onsave?: () => Promise<boolean> | boolean;
    /** After a save that worked; by default back. */
    onsaved?: () => void;
    /** The Save button's text and icon, where the form does more than save. */
    saveLabel?: string;
    saveIcon?: LucideIcon;
    /** Save is held back (e.g. while an image is prepared). */
    saveDisabled?: boolean;
    /** A question asked before leaving ahead of unsaved changes. */
    guard?: () => LeaveQuestion | null;
    /** As wide as the page. */
    wide?: boolean;
    /** The fields are checked by the page, not the browser. */
    novalidate?: boolean;
    /** In a panel (`false`: on the page itself, as a detail view). */
    panel?: boolean;
    /** More in the head, after the heading. */
    head?: Snippet;
    children: Snippet;
  }

  let {
    t,
    title,
    onback,
    backLabel,
    form,
    onsave,
    onsaved,
    saveLabel,
    saveIcon: SaveIcon = Check,
    saveDisabled = false,
    guard,
    wide = false,
    novalidate = false,
    panel = true,
    head,
    children,
  }: Props = $props();

  /** Stands in for a page that keeps no form state of its own. */
  const own = new EditorForm(() => null);
  const state = $derived(form ?? own);

  $effect(() => {
    // What the form holds as the frame opens is what is stored.
    void untrack(() => form?.filled());
  });

  $effect(() =>
    guardLeaving({
      question: () => guard?.() ?? (form?.dirty ? discardQuestion(t) : null),
      leave: () => form?.giveUp(),
    }),
  );

  async function back() {
    if (await confirmLeaving(t)) onback();
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (onsave !== undefined && (await state.save(onsave))) (onsaved ?? onback)();
  }
</script>

{#snippet top()}
  <div class="editor-head">
    <button type="button" onclick={back}><ArrowLeft />{backLabel ?? t('table.back')}</button>
    <h2>{title}</h2>
    {@render head?.()}
  </div>
{/snippet}

{#if onsave !== undefined}
  <form class="panel editor form" class:wide onsubmit={submit} {novalidate}>
    {@render top()}
    <!-- Nothing is typed while it saves: it would count as saved and go. -->
    <fieldset class="contents" disabled={state.saving} inert={state.saving}>
      {@render children()}
    </fieldset>
    <div class="buttons">
      <button class="primary" type="submit" disabled={state.saving || saveDisabled}>
        <SaveIcon />{state.saving ? t('editor.saving') : (saveLabel ?? t('action.save'))}
      </button>
      <button type="button" onclick={back}><X />{t('action.cancel')}</button>
    </div>
  </form>
{:else}
  <section class={panel ? 'panel editor' : 'detail-view'} class:wide>
    {@render top()}
    {@render children()}
  </section>
{/if}
