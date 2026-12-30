<script lang="ts">
  // A stored plan: its name and its sections in order.
  import EditorPanel from './EditorPanel.svelte';
  import HelpTip from './HelpTip.svelte';
  import PlanFields from './PlanFields.svelte';
  import type { Api, EveningTemplate, EveningTemplateInput } from './lib/api';
  import { EditorForm } from './lib/editorForm.svelte';
  import { templateProblem } from './lib/evening';
  import type { Translate } from './lib/i18n';
  import { limitParams, limits } from './lib/limits';
  import type { Profile, RaceFile } from './lib/profiles';

  let {
    template,
    api,
    races,
    change,
    onerror,
    onback,
    t,
  }: {
    /** The one to change; `null`: a new one. */
    template: EveningTemplate | null;
    api: Api;
    races: readonly Profile<RaceFile>[];
    change: (work: () => Promise<unknown>) => Promise<boolean>;
    onerror: (text: string | null) => void;
    onback: () => void;
    t: Translate;
  } = $props();

  // The form is filled once, from the plan as it opened.
  // svelte-ignore state_referenced_locally
  const start = template;
  let input = $state<EveningTemplateInput>({
    name: start?.name ?? '',
    sections: (start?.sections ?? [{ kind: 'race', race_profile: '' }]).map((each) => ({
      ...each,
    })),
  });
  const form = new EditorForm(() => input);

  async function save(): Promise<boolean> {
    const problem = templateProblem(input);
    if (problem !== null) {
      onerror(t(problem, limitParams));
      return false;
    }
    const body = { name: input.name.trim(), sections: input.sections };
    return change(() =>
      start === null ? api.createEveningTemplate(body) : api.updateEveningTemplate(start.id, body),
    );
  }
</script>

<EditorPanel
  {t}
  title={t(start === null ? 'evening.template_new' : 'evening.template_edit')}
  {form}
  onsave={save}
  {onback}
>
  <label>
    <span>{t('evening.name')}</span>
    <input
      bind:value={input.name}
      required
      maxlength={limits.evening_name_chars}
      autocomplete="off"
    />
  </label>
  <fieldset>
    <legend>{t('evening.sections')}<HelpTip {t} text={t('evening.template_hint')} /></legend>
    <PlanFields bind:sections={input.sections} {races} atLeastOne {t} />
  </fieldset>
</EditorPanel>
