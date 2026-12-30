<script lang="ts">
  // The plan in a form: its sections in order, each practice, qualifying or
  // race under a race profile. With `templates` a stored plan may be taken
  // over, as a copy.
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Plus from '@lucide/svelte/icons/plus';
  import DeleteButton from './DeleteButton.svelte';
  import IconButton from './IconButton.svelte';
  import type { EveningTemplate, EveningTemplateSection, SectionKind } from './lib/api';
  import type { Translate } from './lib/i18n';
  import { limits } from './lib/limits';
  import type { Profile, RaceFile } from './lib/profiles';

  let {
    sections = $bindable(),
    races,
    templates = [],
    atLeastOne = false,
    t,
  }: {
    sections: EveningTemplateSection[];
    races: readonly Profile<RaceFile>[];
    /** The stored plans to take over. */
    templates?: readonly EveningTemplate[];
    /** The last section cannot be removed. */
    atLeastOne?: boolean;
    t: Translate;
  } = $props();

  const kinds: SectionKind[] = ['practice', 'qualifying', 'race'];
  const known = (id: string) => races.some((race) => race.id === id);

  function take(id: string) {
    const template = templates.find((each) => String(each.id) === id);
    if (template) sections = template.sections.map((section) => ({ ...section }));
  }

  function add() {
    sections.push({ kind: 'race', race_profile: sections.at(-1)?.race_profile ?? '' });
  }

  function move(index: number, by: -1 | 1) {
    const [section] = sections.splice(index, 1);
    sections.splice(index + by, 0, section);
  }
</script>

{#if templates.length > 0}
  <label class="take">
    <span>{t('race_day.take_plan')}</span>
    <select
      value=""
      onchange={(event) => {
        take(event.currentTarget.value);
        event.currentTarget.value = '';
      }}
    >
      <option value="" disabled>{t('race_day.take_plan_pick')}</option>
      {#each templates as template (template.id)}
        <option value={String(template.id)}>{template.name}</option>
      {/each}
    </select>
  </label>
{/if}
{#if sections.length > 0}
  <ol class="sections">
    {#each sections as section, index (index)}
      <li class="inline-fields">
        <select bind:value={section.kind} aria-label={t('evening.section_kind')}>
          {#each kinds as kind (kind)}
            <option value={kind}>{t(`kind.${kind}`)}</option>
          {/each}
        </select>
        <select
          bind:value={section.race_profile}
          aria-label={t('evening.section_profile')}
          aria-invalid={section.race_profile !== '' && races.length > 0
            ? !known(section.race_profile)
            : undefined}
          required
        >
          <option value="" disabled>{t('evening.section_profile')}</option>
          {#each races as race (race.id)}
            <option value={race.id}>{race.profile.name}</option>
          {/each}
          {#if section.race_profile !== '' && !known(section.race_profile)}
            <option value={section.race_profile}>{section.race_profile}</option>
          {/if}
        </select>
        <span class="row-actions">
          <IconButton
            icon={ArrowUp}
            label={t('evening.move_up')}
            disabled={index === 0}
            onclick={() => move(index, -1)}
          />
          <IconButton
            icon={ArrowDown}
            label={t('evening.move_down')}
            disabled={index === sections.length - 1}
            onclick={() => move(index, 1)}
          />
          <DeleteButton
            label={t('evening.remove_section')}
            disabled={atLeastOne && sections.length === 1}
            onclick={() => sections.splice(index, 1)}
          />
        </span>
      </li>
    {/each}
  </ol>
{/if}
<div class="buttons">
  <button type="button" onclick={add} disabled={sections.length >= limits.evening_sections}>
    <Plus />{t('evening.add_section')}
  </button>
</div>

<style>
  .take {
    max-width: 30em;
  }

  .sections {
    margin: 0;
    padding-left: 1.5em;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .sections li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }

  /* The race profiles take the rest of the line, so the buttons of all
     sections line up. */
  .sections select:last-of-type {
    flex: 1 1 14em;
    min-width: 0;
  }

  /* On a phone the race profile stands below its kind and buttons. */
  @media (max-width: 640px) {
    .sections {
      gap: 14px;
      padding-left: 1.2em;
    }

    .sections select:first-of-type {
      flex: 1 1 5em;
      min-width: 0;
      padding-inline: 6px 0;
    }

    .sections select:last-of-type {
      order: 1;
      flex-basis: 100%;
    }
  }
</style>
