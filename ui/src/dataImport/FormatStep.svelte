<script lang="ts">
  // The first step of a data import: which format the data is in, each as
  // it describes itself.
  import type { SourceFormat } from '../lib/api';
  import { sortedKinds } from '../lib/dataImport';
  import type { Translate } from '../lib/i18n';

  let {
    t,
    formats,
    chosen,
    onchoose,
  }: {
    t: Translate;
    formats: readonly SourceFormat[];
    chosen: string | null;
    onchoose: (format: SourceFormat) => void;
  } = $props();

  const id = $props.id();

  const fileText = (file: SourceFormat['files'][number]) =>
    file.with === null
      ? file.name
      : t('data_import.format.with', { name: file.name, with: file.with });
</script>

<fieldset class="plain">
  <legend>{t('data_import.format.question')}</legend>
  {#each formats as format (format.id)}
    <div class="format" class:chosen={format.id === chosen}>
      <label class="check">
        <input
          type="radio"
          name={id}
          checked={format.id === chosen}
          aria-describedby="{id}-{format.id}"
          onchange={() => onchoose(format)}
        />
        <span>{format.name}</span>
        {#if format.older_versions}
          <span class="tag">{t('data_import.format.older')}</span>
        {/if}
      </label>
      <dl class="facts" id="{id}-{format.id}">
        <dt>{t('data_import.format.folder')}</dt>
        <dd><code>{format.folder}</code></dd>
        <dt>{t('data_import.format.delivers')}</dt>
        <dd>
          {sortedKinds(format.delivers)
            .map((kind) => t(`data_import.kind.${kind}`))
            .join(', ')}
        </dd>
      </dl>
      <details class="fold">
        <summary>{t('data_import.format.files')}</summary>
        <ul class="files">
          {#each format.files as file (file.name)}
            <li>{fileText(file)}</li>
          {/each}
        </ul>
      </details>
      {#if !format.preview}
        <p class="hint">{t('data_import.format.no_preview')}</p>
      {/if}
    </div>
  {/each}
</fieldset>

<style>
  .format {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: 10px;
  }

  .format.chosen {
    border-color: var(--accent);
  }

  label.check {
    flex-wrap: wrap;
    color: var(--fg);
  }

  .files {
    columns: 220px;
    margin: 0;
    padding-left: 24px;
    overflow-wrap: anywhere;
  }

  @media (max-width: 600px) {
    dl.facts {
      grid-template-columns: minmax(0, 1fr);
      gap: 2px;
    }

    dl.facts dd:not(:last-child) {
      margin-bottom: 6px;
    }
  }
</style>
