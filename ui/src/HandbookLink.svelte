<script lang="ts">
  // The "?" in the header of a page: opens the handbook page about it in a
  // new tab (`lib/help.ts`), on a page with tabs the one about the `tab`
  // open. An icon-only button look, named by its
  // tooltip and for screen readers; not printed. `corner` places it in the
  // top right corner of the page's `main` (made `position: relative`), for
  // the setup page, which has no header.
  import CircleQuestionMark from '@lucide/svelte/icons/circle-question-mark';
  import { handbookUrl, type HelpPlace } from './lib/help';
  import type { Translate } from './lib/i18n';
  import type { Tab } from './lib/menu';

  let {
    t,
    place,
    tab,
    corner = false,
  }: { t: Translate; place: HelpPlace; tab?: Tab; corner?: boolean } = $props();
</script>

<a
  class="button icon-only handbook-link no-print"
  class:corner
  href={handbookUrl(place, tab)}
  target="_blank"
  rel="noopener"
  title={t('help.handbook_page')}
>
  <CircleQuestionMark />
  <span class="visually-hidden">{t('help.handbook_page')}</span>
</a>

<style>
  .corner {
    position: absolute;
    top: 16px;
    right: 16px;
  }
</style>
