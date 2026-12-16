<script lang="ts">
  // The result of something the user did, in one look and place: a success
  // (`.success`, a status) goes after a few seconds, an error (`.error`, an
  // alert) stays until the page sets the next one or clears it
  // (lib/notice.ts).
  import { expireLater, type Outcome } from './lib/notice';

  let {
    notice,
    overEditor = false,
  }: {
    notice: Outcome | null | undefined;
    /** Above a list page's form: as wide as the form (`over-editor`;
     * `wide` above a form as wide as the page). */
    overEditor?: boolean | 'wide';
  } = $props();

  /** The success that has been shown long enough. */
  let expired = $state.raw<Outcome | null>(null);

  $effect(() => {
    const shown = notice ?? null;
    return expireLater(shown, () => (expired = shown));
  });
</script>

{#if notice && notice !== expired}
  <p
    class={notice.ok ? 'success' : 'error'}
    class:over-editor={overEditor !== false}
    class:wide={overEditor === 'wide'}
    role={notice.ok ? 'status' : 'alert'}
  >
    {notice.text}
  </p>
{/if}
