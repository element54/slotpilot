<script lang="ts">
  // The mark behind a lap that counts while its time does not (off pace:
  // begun in the heat before, or completed rolling out after the time),
  // with the reason as its tooltip and for screen readers. A list with room
  // explains it below too (`laps.off_pace_note`).
  import type { Translate } from './lib/i18n';

  let { t }: { t: Translate } = $props();
</script>

<span role="img" aria-label={t('laps.off_pace')} title={t('laps.off_pace')}>*</span>
