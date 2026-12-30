<script lang="ts">
  // In setup without a race day under way: the one planned next, to drive,
  // and the way to one nobody planned. Everything else about race days is
  // on their own page.
  import CalendarDays from '@lucide/svelte/icons/calendar-days';
  import Play from '@lucide/svelte/icons/play';
  import type { Api, Evening } from './lib/api';
  import { formatDate } from './lib/format';
  import type { Language, Translate } from './lib/i18n';
  import { pageUrl } from './lib/menu';
  import { dayTitle, nextDay, UNPLANNED } from './lib/raceDay';
  import { localDay } from './lib/statistics';

  let { api, t, language }: { api: Api; t: Translate; language: Language } = $props();

  const today = localDay(new Date().toISOString());
  let day = $state<Evening | null>(null);
  let loaded = $state(false);
  $effect(() => {
    let current = true;
    api.evenings().then(
      (days) => {
        if (!current) return;
        day = nextDay(days, today);
        loaded = true;
      },
      // The links lead there all the same.
      () => {},
    );
    return () => (current = false);
  });

  const said = $derived.by(() => {
    if (day === null) return loaded ? t('evening.none') : null;
    const name = dayTitle(day, t);
    const planned = day.day.date;
    if (planned === null) return t('race_day.undated', { name });
    if (planned === today) return t('race_day.today', { name });
    const date = formatDate(planned, language, 'weekday');
    return t(planned > today ? 'race_day.upcoming' : 'race_day.missed', { name, date });
  });
  const start = (id: string) => pageUrl('race_days', { kind: 'start', id }, 'dates');
</script>

<section class="panel wide">
  <h2 class="section-head">
    <CalendarDays />
    <a class="alone" href={pageUrl('race_days')}>{t('race_days.title_days')}</a>
  </h2>
  {#if said}<p class:next={day !== null} class:muted={day === null}>{said}</p>{/if}
  <div class="buttons">
    {#if day !== null}
      <a class="button" href={start(String(day.id))}><Play />{t('race_day.drive')}</a>
    {/if}
    <a class="button" href={start(UNPLANNED)}>{t('race_day.drive_unplanned')}</a>
  </div>
</section>

<style>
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
  }
</style>
