<script lang="ts">
  // The second step: who of the package is who here. Those nobody can tell
  // stand first, then those that are new unless somebody here with nearly
  // that name is the same; whoever was found by name, and who is new for
  // sure, is one line that opens.
  import { type MatchKind, type SeriesPackageUnknown } from '../lib/api';
  import type { ComboOption } from '../lib/combo';
  import type { Language, Translate } from '../lib/i18n';
  import {
    clashes,
    matchGroups,
    lookalikes,
    matchKinds,
    targetOf,
    type MatchGroups,
  } from '../lib/seriesPackage';
  import type { PackageImport } from '../lib/seriesPackageImport.svelte';
  import { hereEntries, type HereEntry } from '../lib/seriesPackageTexts';
  import MatchRow from './MatchRow.svelte';

  let { t, language, work }: { t: Translate; language: Language; work: PackageImport } = $props();

  const headings = {
    drivers: 'roster.drivers',
    cars: 'roster.cars',
    teams: 'teams.title',
  } as const;

  const kinds = $derived(
    matchKinds
      .map((kind) => {
        const items = work.content?.[kind] ?? [];
        const here = hereEntries(t, language, work.here, kind);
        const like = new Map(items.map((item) => [item.uuid, lookalikes(item, here)]));
        return {
          kind,
          items,
          like,
          groups: matchGroups(items, (item) => like.get(item.uuid) ?? []),
          twice: clashes(work.choices, kind, items),
          here,
        };
      })
      .filter(({ items }) => items.length > 0),
  );

  const foldText = (kind: MatchKind, group: 'found' | 'fresh', count: number) =>
    group === 'found'
      ? t(`series_package.match.found.${kind}`, { count })
      : t(`series_package.new.${kind}`, { count });

  /** Whether one of `items` needs a look, so that its fold is open. */
  const needsLook = (items: MatchGroups['found'], twice: ReadonlyMap<string, string[]>) =>
    items.some((item) => twice.has(item.uuid));

  /** Everybody here to choose from, those it may be first. */
  function entriesFor(like: readonly HereEntry[], here: readonly HereEntry[]): ComboOption[] {
    const likely = new Set(like.map((each) => each.id));
    const option =
      (group: string) =>
      ({ id, name, detail }: HereEntry) => ({
        value: String(id),
        text: name,
        detail,
        group,
      });
    return [
      { value: 'new', text: t('series_package.match.new') },
      ...here.filter((each) => likely.has(each.id)).map(option(t('series_package.match.likely'))),
      ...here.filter((each) => !likely.has(each.id)).map(option(t('series_package.match.others'))),
    ];
  }
</script>

<p class="hint">{t('series_package.match.hint')}</p>
{#each kinds as { kind, groups, twice, like, here } (kind)}
  {#snippet rows(items: readonly SeriesPackageUnknown[])}
    <ul class="rows">
      {#each items as item (item.uuid)}
        {@const target = targetOf(work.choices, kind, item)}
        <MatchRow
          {t}
          {language}
          {kind}
          {item}
          upload={work.upload?.id ?? ''}
          {target}
          chosen={here.find((each) => each.id === target) ?? null}
          entries={entriesFor(like.get(item.uuid) ?? [], here)}
          alike={item.suggested !== null ? [] : (like.get(item.uuid) ?? [])}
          also={twice.get(item.uuid) ?? []}
          onmatch={(to) => work.match(kind, item.uuid, to)}
        />
      {/each}
    </ul>
  {/snippet}
  <section>
    <h3>{t(headings[kind])}</h3>
    {#if groups.open.length + groups.alike.length > 0}
      {@render rows([...groups.open, ...groups.alike])}
    {/if}
    {#each ['found', 'fresh'] as const as group (group)}
      {#if groups[group].length > 0}
        <details class="fold" open={needsLook(groups[group], twice) || undefined}>
          <summary>{foldText(kind, group, groups[group].length)}</summary>
          {@render rows(groups[group])}
        </details>
      {/if}
    {/each}
  </section>
{/each}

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

  /* Its rows stack where it is narrow, also beside an open menu. */
  .rows {
    container-type: inline-size;
    display: flex;
    flex-direction: column;
    max-width: 1000px;
    margin: 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 10px;
    list-style: none;
  }
</style>
