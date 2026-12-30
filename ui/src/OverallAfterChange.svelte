<script lang="ts">
  // What became of the overall result of a race in heats when race control
  // gave or took back a penalty or a correction in one of its heats, with
  // a link to it. It stays as long as the changed heat is shown.
  import type { OverallAfterChange } from './lib/api';
  import type { Translate } from './lib/i18n';
  import { pageUrl, type Editor } from './lib/menu';

  let {
    overall,
    onopen,
    t,
  }: {
    overall: OverallAfterChange;
    onopen: (editor: Editor) => void;
    t: Translate;
  } = $props();

  const target = $derived<Editor>({ kind: 'view', id: String(overall.id) });
  const text = $derived(
    overall.worked_out
      ? t('results.overall_worked_out')
      : overall.reason === 'heats_missing'
        ? t('results.overall_heats_missing')
        : t('results.overall_does_not_fit'),
  );
</script>

<p class="{overall.worked_out ? 'success' : 'warning'} no-print" role="status">
  {text}
  <a
    href={pageUrl('results', target)}
    onclick={(event) => {
      event.preventDefault();
      onopen(target);
    }}
  >
    {t('results.overall_show')}
  </a>
</p>
