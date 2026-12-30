<script lang="ts">
  // The points of a series in its form: taken over from a template, then
  // changed as wished, with the bonuses; and the templates kept.
  import Plus from '@lucide/svelte/icons/plus';
  import DeleteButton from './DeleteButton.svelte';
  import HelpTip from './HelpTip.svelte';
  import type { Api, PointsScheme, PointsSchemes } from './lib/api';
  import { confirmDelete } from './lib/confirm';
  import type { Translate } from './lib/i18n';
  import { limits } from './lib/limits';
  import { pointsFromText, pointsText } from './lib/series';

  let {
    scheme = $bindable(),
    pointsTyped = $bindable(),
    schemes,
    api,
    change,
    t,
  }: {
    scheme: PointsScheme;
    /** The points by place, as typed. */
    pointsTyped: string;
    schemes: PointsSchemes;
    api: Api;
    /** Runs a change of the templates, then loads them again. */
    change: (work: () => Promise<unknown>) => Promise<boolean>;
    t: Translate;
  } = $props();

  let templateName = $state('');
  const typedPoints = $derived(pointsFromText(pointsTyped));

  /** Copies a points scheme into the form, as a series takes its own copy. */
  function chooseTemplate(value: string) {
    const [kind, key] = value.split(':');
    const found =
      kind === 'builtin'
        ? schemes.builtin.find((each) => each.name === key)?.scheme
        : schemes.saved.find((each) => String(each.id) === key)?.scheme;
    if (!found) return;
    scheme = { ...found };
    pointsTyped = pointsText(found.points ?? []);
  }

  async function saveTemplate() {
    const name = templateName.trim();
    if (typedPoints === null || name === '') return;
    const kept = { ...scheme, points: typedPoints };
    if (await change(() => api.createPointsScheme(name, kept))) templateName = '';
  }

  async function removeTemplate(id: number, name: string) {
    if (!(await confirmDelete(t, name, t('series.delete_scheme_consequence')))) return;
    void change(() => api.deletePointsScheme(id));
  }
</script>

<label>
  <span>{t('series.template')}</span>
  <select value="" onchange={(event) => chooseTemplate(event.currentTarget.value)}>
    <option value="">{t('series.template_pick')}</option>
    {#each schemes.builtin as each (each.name)}
      <option value="builtin:{each.name}">{t(`series.builtin.${each.name as 'f1'}`)}</option>
    {/each}
    {#each schemes.saved as each (each.id)}
      <option value="saved:{each.id}">{each.name}</option>
    {/each}
  </select>
</label>
<label class="check">
  <input type="checkbox" bind:checked={scheme.linear} />
  {t('series.linear')}
</label>
<div class="labelled">
  <span class="with-help">
    <label for="series-points">{t('series.points')}</label>
    <HelpTip
      {t}
      topic={t('series.points')}
      text={scheme.linear ? t('series.linear_hint') : t('series.points_hint')}
    />
  </span>
  <input
    id="series-points"
    bind:value={pointsTyped}
    disabled={scheme.linear}
    placeholder="25, 18, 15, 12, 10, 8, 6, 4, 2, 1"
    aria-invalid={typedPoints === null}
    autocomplete="off"
  />
</div>
<div class="pair">
  <label>
    <span>{t('series.fastest_lap')}</span>
    <input type="number" min="0" max={limits.series_points} bind:value={scheme.fastest_lap} />
  </label>
  <label>
    <span>{t('series.pole')}</span>
    <input type="number" min="0" max={limits.series_points} bind:value={scheme.pole} />
  </label>
</div>
<label>
  <span>{t('series.participation')}</span>
  <input type="number" min="0" max={limits.series_points} bind:value={scheme.participation} />
</label>
<div class="inline-fields">
  <input
    class="template-name"
    bind:value={templateName}
    placeholder={t('series.template_name')}
    aria-label={t('series.template_name')}
    maxlength={limits.series_name_chars}
  />
  <button
    type="button"
    onclick={saveTemplate}
    disabled={templateName.trim() === '' || typedPoints === null}
  >
    <Plus />{t('series.save_template')}
  </button>
</div>
{#if schemes.saved.length > 0}
  <ul class="templates">
    {#each schemes.saved as each (each.id)}
      <li>
        <span>{each.name}</span>
        <DeleteButton
          label={t('series.delete_template')}
          onclick={() => removeTemplate(each.id, each.name)}
        />
      </li>
    {/each}
  </ul>
{/if}

<style>
  .template-name {
    flex: 1 1 14em;
    min-width: 0;
  }

  .templates {
    margin: 0;
    padding-left: 1.5em;
  }

  .templates li {
    display: flex;
    align-items: center;
    gap: 4px;
  }
</style>
