<script lang="ts">
  // The buttons of a race day, in a row of a table or (`page`) above its
  // page. Driving it and opening it again are decisions and keep their
  // text; the rest of a row are icons.
  import CalendarCheck from '@lucide/svelte/icons/calendar-check';
  import CalendarX from '@lucide/svelte/icons/calendar-x';
  import Eye from '@lucide/svelte/icons/eye';
  import LockOpen from '@lucide/svelte/icons/lock-open';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Play from '@lucide/svelte/icons/play';
  import Trash from '@lucide/svelte/icons/trash';
  import DeleteButton from './DeleteButton.svelte';
  import IconButton from './IconButton.svelte';
  import type { Evening } from './lib/api';
  import type { Translate } from './lib/i18n';
  import { isFixed, mayCancel, mayReopen, type DayActs } from './lib/raceDay';

  let {
    day,
    acts,
    mayEdit,
    /** Another day is under way: none begins or opens. */
    busy,
    primary = false,
    page = false,
    t,
  }: {
    day: Evening;
    acts: DayActs;
    mayEdit: boolean;
    busy: boolean;
    /** The one to drive next. */
    primary?: boolean;
    page?: boolean;
    t: Translate;
  } = $props();

  const drives = $derived(day.status === 'planned' || day.status === 'under_way');
  /** It cannot begin while another one is under way. */
  const held = $derived(busy && day.status === 'planned');
</script>

{#if mayEdit && drives && !isFixed(day)}
  <button
    class:primary={primary && !held}
    disabled={held}
    title={held ? t('race_day.busy') : undefined}
    onclick={() => acts.drive(day)}
  >
    <Play />{t('race_day.drive')}
  </button>
{:else if mayEdit && mayReopen(day)}
  <button
    disabled={busy}
    title={busy ? t('race_day.busy') : t('race_day.reopen_hint')}
    onclick={() => acts.reopen(day)}
  >
    <LockOpen />{t('race_day.reopen')}
  </button>
{/if}
{#if !page}
  <IconButton icon={Eye} label={t('evening.open')} onclick={() => acts.view(day)} />
{/if}
{#if mayEdit && !isFixed(day)}
  {#if page}
    <button onclick={() => acts.edit(day)}><Pencil />{t('race_day.edit')}</button>
    {#if mayCancel(day)}
      <button onclick={() => acts.cancel(day)}>
        {#if day.status === 'cancelled'}
          <CalendarCheck />{t('race_day.uncancel')}
        {:else}
          <CalendarX />{t('race_day.cancel')}
        {/if}
      </button>
    {/if}
    <button class="danger" onclick={() => acts.remove(day)}>
      <Trash />{t('evening.delete')}
    </button>
  {:else}
    <IconButton icon={Pencil} label={t('race_day.edit')} onclick={() => acts.edit(day)} />
    {#if mayCancel(day)}
      <IconButton
        icon={day.status === 'cancelled' ? CalendarCheck : CalendarX}
        label={t(day.status === 'cancelled' ? 'race_day.uncancel' : 'race_day.cancel')}
        onclick={() => acts.cancel(day)}
      />
    {/if}
    <DeleteButton label={t('evening.delete')} onclick={() => acts.remove(day)} />
  {/if}
{/if}

<style>
  .danger {
    margin-left: auto;
  }
</style>
