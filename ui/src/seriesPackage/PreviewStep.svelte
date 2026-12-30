<script lang="ts">
  // The last step before the import: in a sentence what changes, then what
  // needs a decision (changed on both sides, deleted here), then the rest
  // folded, of which what is new can be left out.
  import RotateCw from '@lucide/svelte/icons/rotate-cw';
  import { formatWhen } from '../lib/format';
  import type { Language, MessageKey, Translate } from '../lib/i18n';
  import {
    conflictsOf,
    deletedOf,
    mayLeaveOut,
    nothingToDo,
    restOf,
    sumsOf,
    type ItemKind,
    type Told,
  } from '../lib/seriesPackage';
  import type { PackageImport } from '../lib/seriesPackageImport.svelte';
  import {
    changesText,
    itemName,
    itemPlace,
    noteText,
    restText,
    sumsText,
  } from '../lib/seriesPackageTexts';
  import Conflict from './Conflict.svelte';

  let { t, language, work }: { t: Translate; language: Language; work: PackageImport } = $props();

  const kindNames: Record<ItemKind, MessageKey> = {
    series: 'series.assigned',
    days: 'race_days.title_days',
    results: 'results.title',
    drivers: 'roster.drivers',
    cars: 'roster.cars',
    teams: 'teams.title',
    race_profiles: 'profiles.races',
  };

  /** One of a kind. */
  const oneName: Record<ItemKind, MessageKey> = {
    series: 'series.assigned',
    days: 'evening.title',
    results: 'certificate.result',
    drivers: 'statistics.kind.driver',
    cars: 'statistics.kind.car',
    teams: 'statistics.kind.team',
    race_profiles: 'results.race_profile',
  };

  const preview = $derived(work.preview);
  const sums = $derived(preview === null ? null : sumsOf(preview));
  const nothing = $derived(sums !== null && nothingToDo(sums));
  const conflicts = $derived(preview === null ? [] : conflictsOf(preview));
  const deleted = $derived(preview === null ? [] : deletedOf(preview));
  const rest = $derived(preview === null ? [] : restOf(preview));

  /** A conflict's side at once as clicked, before the service answers. */
  const sideOf = ({ item }: Told) =>
    work.choices.conflicts[item.uuid] ?? item.conflict?.side ?? 'here';
  const comesBack = ({ item }: Told) =>
    item.required || work.choices.takeDeleted.includes(item.uuid);
</script>

{#if work.importing}
  <progress aria-label={t('series_package.importing')}></progress>
  <p role="status">{t('series_package.importing')}</p>
  <p class="hint">{t('series_package.goes_on')}</p>
{:else if preview === null}
  {#if work.previewing}
    <p class="muted" role="status">{t('series_package.calculating')}</p>
  {:else}
    <div class="buttons">
      <button type="button" onclick={() => void work.refresh()}>
        <RotateCw />{t('series_package.again')}
      </button>
    </div>
  {/if}
{:else}
  {#if sums !== null}
    <p class="sums" role="status" aria-busy={work.previewing}>
      {nothing ? t('series_package.nothing') : sumsText(t, sums)}
    </p>
  {/if}
  {#each preview.notes as note, index (index)}
    <p class="hint">{noteText(t, note)}</p>
  {/each}

  {#if conflicts.length > 0}
    <section>
      <h3>{t('series_package.conflict.title')}</h3>
      <p class="hint">{t('series_package.conflict.hint')}</p>
      {#each conflicts as told (told.item.uuid)}
        <Conflict
          {t}
          {language}
          upload={work.upload?.id ?? ''}
          here={work.here}
          {told}
          title={`${t(oneName[told.kind])}: ${itemName(t, preview, told)}`}
          side={sideOf(told)}
          onside={(side) => work.takeSide(told.item.uuid, side)}
        />
      {/each}
    </section>
  {/if}

  {#if deleted.length > 0}
    <fieldset class="plain">
      <legend>{t('series_package.deleted.title')}</legend>
      <p class="hint">{t('series_package.deleted.hint')}</p>
      {#each deleted as told (told.item.uuid)}
        {@const { item } = told}
        <label class="check">
          <input
            type="checkbox"
            checked={comesBack(told)}
            disabled={item.required}
            onchange={(event) => work.takeDeleted(item.uuid, event.currentTarget.checked)}
          />
          <span>
            {t(oneName[told.kind])}: <strong>{itemName(t, preview, told)}</strong>
            <span class="muted">
              {[
                itemPlace(language, item),
                item.deleted_at &&
                  t('series_package.deleted.when', { when: formatWhen(item.deleted_at, language) }),
                item.required && t('series_package.needed'),
              ]
                .filter(Boolean)
                .join(' · ')}
            </span>
          </span>
        </label>
      {/each}
    </fieldset>
  {/if}

  {#if rest.length > 0}
    <section>
      {#if !nothing}
        <h3>
          {t(conflicts.length + deleted.length > 0 ? 'series_package.rest' : 'series_package.all')}
        </h3>
      {/if}
      {#each rest as group (group.kind)}
        {#if group.items.length === 0}
          <p class="only">{t(kindNames[group.kind])}: {restText(t, group)}</p>
        {:else}
          <details class="fold">
            <summary>{t(kindNames[group.kind])}: {restText(t, group)}</summary>
            {#if group.kind === 'results' && group.fresh + group.leftOut > 0}
              <p class="hint">{t('series_package.results_hint')}</p>
            {/if}
            <ul>
              {#each group.items as item (item.uuid)}
                {@const told = { kind: group.kind, item }}
                {@const more = [
                  itemPlace(language, item),
                  item.status === 'updated' &&
                    `${t('series_package.changed')} ${changesText(t, language, item.differences ?? [])}`,
                  item.status === 'kept' && t(`series_package.kept.${item.reason ?? 'newer_here'}`),
                  item.status === 'new' &&
                    item.required &&
                    group.kind !== 'results' &&
                    group.kind !== 'series' &&
                    t('series_package.needed'),
                ]
                  .filter(Boolean)
                  .join(' · ')}
                <li>
                  {#if mayLeaveOut(told)}
                    <label class="check">
                      <input
                        type="checkbox"
                        checked={!work.choices.leaveOut.includes(item.uuid)}
                        onchange={(event) => work.leaveOut(item.uuid, !event.currentTarget.checked)}
                      />
                      <span>
                        <strong>{itemName(t, preview, told)}</strong>
                        <span class="muted">{more}</span>
                      </span>
                    </label>
                  {:else}
                    <strong>{itemName(t, preview, told)}</strong>
                    <span class="muted">{more}</span>
                  {/if}
                </li>
              {/each}
            </ul>
          </details>
        {/if}
      {/each}
    </section>
  {/if}
  {#if !nothing}<p class="hint">{t('data_import.summary.backup')}</p>{/if}
{/if}

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  h3,
  p {
    margin: 0;
  }

  .sums {
    font-size: var(--text-lg);
    font-weight: 600;
  }

  .sums[aria-busy='true'] {
    opacity: 0.6;
  }

  /* Level with the folds, which have an arrow. */
  .only {
    padding-left: 14px;
  }

  fieldset {
    gap: 8px;
  }

  label.check {
    color: inherit;
    font-size: inherit;
    font-weight: inherit;
  }

  label.check,
  li {
    overflow-wrap: anywhere;
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding-left: 14px;
    list-style: none;
  }
</style>
