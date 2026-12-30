<script lang="ts">
  // Something changed here and where the package comes from: what differs,
  // side by side, and which of the two is taken.
  import { seriesPackageFileUrl, type SeriesPackageSide } from '../lib/api';
  import { formatWhen } from '../lib/format';
  import type { Language, Translate } from '../lib/i18n';
  import type { Here, Told } from '../lib/seriesPackage';
  import { fieldText, valueText } from '../lib/seriesPackageTexts';

  let {
    t,
    language,
    upload,
    here,
    told,
    title,
    side,
    onside,
  }: {
    t: Translate;
    language: Language;
    /** The upload the photos and melodies of the package are in. */
    upload: string;
    here: Here;
    told: Told;
    title: string;
    /** The one taken. */
    side: SeriesPackageSide;
    onside: (side: SeriesPackageSide) => void;
  } = $props();

  const id = $props.id();
  const sides = ['here', 'there'] as const;
  const conflict = $derived(told.item.conflict);
  const changedAt = (of: SeriesPackageSide) =>
    (of === 'here' ? conflict?.here_changed_at : conflict?.there_changed_at) ?? null;
  /** Only with both times known one of them is the newer. */
  const newer = $derived(
    changedAt('here') !== null && changedAt('there') !== null ? conflict?.preselected : null,
  );

  /** Where a photo or melody of a side is served. */
  function fileUrl(field: 'photo' | 'melody', of: SeriesPackageSide, value: string): string | null {
    if (of === 'there') return seriesPackageFileUrl(upload, value);
    const { kind, item } = told;
    if (kind !== 'drivers' && kind !== 'cars' && kind !== 'teams') return null;
    const own = here[kind].find((each) => each.id === item.id);
    if (own === undefined) return null;
    return field === 'photo'
      ? 'photo' in own
        ? own.photo
        : null
      : 'melody' in own
        ? own.melody
        : null;
  }
</script>

<fieldset>
  <legend>{title}</legend>
  <table>
    <thead>
      <tr>
        <td></td>
        {#each sides as of (of)}
          <th scope="col" class:taken={side === of}>
            <label class="check">
              <input type="radio" name={id} checked={side === of} onchange={() => onside(of)} />
              <span>
                {t(`series_package.side.${of}`)}
                {#if newer === of}<span class="tag">{t('series_package.newer')}</span>{/if}
                <span class="below-name">
                  {changedAt(of) === null
                    ? t('series_package.changed_unknown')
                    : t('series_package.changed_at', {
                        when: formatWhen(changedAt(of) ?? '', language),
                      })}
                </span>
              </span>
            </label>
          </th>
        {/each}
      </tr>
    </thead>
    <tbody>
      {#each told.item.differences ?? [] as difference (difference.field)}
        <tr>
          <th scope="row">{fieldText(t, difference.field)}</th>
          {#each sides as of (of)}
            {@const { field } = difference}
            {@const value = difference[of]}
            <!-- The whole side can be clicked; the keyboard has its radio
                 button. -->
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
            <td class:taken={side === of} onclick={() => side !== of && onside(of)}>
              {#if (field === 'photo' || field === 'melody') && value}
                {@const url = fileUrl(field, of, value)}
                {#if url === null}
                  {t('series_package.yes')}
                {:else if field === 'photo'}
                  <img src={url} alt={t('series_package.field.photo')} />
                {:else}
                  <audio controls preload="none" src={url}></audio>
                {/if}
              {:else}
                {valueText(t, language, difference, of)}
              {/if}
            </td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
</fieldset>

<style>
  fieldset {
    max-width: 900px;
    padding-top: 4px;
  }

  legend {
    overflow-wrap: anywhere;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
  }

  thead td {
    width: 26%;
  }

  th,
  td {
    padding: 6px 8px;
    text-align: left;
    vertical-align: top;
    overflow-wrap: anywhere;
    hyphens: auto;
  }

  thead th {
    font-weight: 600;
  }

  tbody th {
    color: var(--muted);
    font-weight: 400;
  }

  tbody td {
    cursor: pointer;
  }

  tbody td:not(.taken) {
    color: var(--muted);
  }

  .taken {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }

  thead .taken {
    border-radius: 8px 8px 0 0;
  }

  tbody tr:last-child .taken {
    border-radius: 0 0 8px 8px;
  }

  .below-name {
    font-weight: 400;
  }

  /* On a phone each field stands above its two values. */
  @media (max-width: 640px) {
    tr {
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    thead td {
      display: none;
    }

    tbody th {
      grid-column: 1 / -1;
      padding-bottom: 0;
      font-size: var(--text-sm);
    }
  }

  label.check {
    align-items: start;
    color: var(--fg);
    font-weight: inherit;
  }

  .tag {
    border-color: var(--accent);
    color: var(--fg);
  }

  img {
    display: block;
    max-width: 96px;
    max-height: 96px;
    border-radius: 8px;
  }

  audio {
    width: 100%;
    max-width: 260px;
  }
</style>
