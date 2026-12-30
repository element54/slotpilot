<script lang="ts">
  // One of the package that is not known here, and who or what it is here.
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import Avatar from '../Avatar.svelte';
  import PickBox from '../PickBox.svelte';
  import { seriesPackageFileUrl, type MatchKind, type SeriesPackageUnknown } from '../lib/api';
  import type { ComboOption } from '../lib/combo';
  import type { Language, Translate } from '../lib/i18n';
  import { traitsText, type HereEntry } from '../lib/seriesPackageTexts';

  let {
    t,
    language,
    kind,
    item,
    upload,
    target,
    chosen,
    entries,
    alike,
    also,
    onmatch,
  }: {
    t: Translate;
    language: Language;
    kind: MatchKind;
    item: SeriesPackageUnknown;
    /** The upload its photo is in. */
    upload: string;
    /** Who it is here: an id, `null` for a new one, `undefined` while that
     * is open. */
    target: number | null | undefined;
    /** The one here `target` names. */
    chosen: HereEntry | null;
    entries: ComboOption[];
    /** Who here comes close to a new or open one. */
    alike: readonly HereEntry[];
    /** The names of others that are the same one here. */
    also: readonly string[];
    onmatch: (target: number | null) => void;
  } = $props();

  const details = $derived(traitsText(t, language, item.traits));
  const photo = $derived(
    item.traits.photo ? seriesPackageFileUrl(upload, item.traits.photo) : null,
  );
  const value = $derived(target === undefined ? '' : target === null ? 'new' : String(target));
</script>

{#snippet face(photo: string | null, short_name: string)}
  {#if kind !== 'cars'}
    <Avatar driver={{ photo, short_name }} />
  {:else if photo}
    <img class="car" src={photo} alt="" />
  {:else}
    <span class="car"></span>
  {/if}
{/snippet}

<li class:open={target === undefined} class:twice={also.length > 0}>
  <div class="one">
    {@render face(photo, item.traits.short_name ?? '')}
    <span class="text">
      <strong>{item.name}</strong>
      {#if target === undefined}<span class="tag">{t('series_package.match.open')}</span>{/if}
      {#if details}<span class="below-name">{details}</span>{/if}
    </span>
  </div>
  <span class="arrow"><ArrowRight /></span>
  <div class="one">
    {#if chosen}{@render face(chosen.photo, chosen.short_name)}{:else}<span class="car"></span>{/if}
    <span class="text">
      <PickBox
        {t}
        {value}
        {entries}
        label={t(`series_package.match.who.${kind}`, { name: item.name })}
        placeholder={t('clash.choose')}
        onchange={(to) => onmatch(to === 'new' ? null : Number(to))}
      />
      {#if chosen?.detail}<span class="below-name">{chosen.detail}</span>{/if}
      {#if target == null && alike.length > 0}
        <span class="below-name">
          {t('series_package.match.alike', {
            names: alike
              .map(({ name, detail }) => (detail ? `${name} (${detail})` : name))
              .join(', '),
          })}
        </span>
      {/if}
      {#if also.length > 0}
        <span class="also" role="alert">
          {t('series_package.match.also', { names: also.join(', ') })}
        </span>
      {/if}
    </span>
  </div>
</li>

<style>
  li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
    align-items: center;
    gap: 6px 12px;
    padding: 8px 12px;
    border-left: 4px solid transparent;
  }

  li + :global(li) {
    border-top: 1px solid var(--border);
  }

  li.open {
    border-left-color: var(--fuel-low);
  }

  li.twice {
    border-left-color: var(--paused-fg);
  }

  .open .tag {
    border-color: var(--fuel-low);
    color: var(--fg);
  }

  .one {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .text {
    flex: 1 1 auto;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .arrow {
    color: var(--muted);
  }

  .car {
    width: 40px;
    height: 40px;
    flex: none;
    border-radius: 6px;
    object-fit: contain;
  }

  .also {
    display: block;
    margin-top: 4px;
    color: var(--paused-fg);
    font-size: var(--text-sm);
  }

  @container (max-width: 640px) {
    li {
      grid-template-columns: minmax(0, 1fr);
    }

    .arrow {
      display: none;
    }
  }
</style>
