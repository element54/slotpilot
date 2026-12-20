<script lang="ts">
  // The driver changes tab of the race profile editor: the plan of changes
  // and the rules of the teams' stints.

  import type { Snippet } from 'svelte';
  import HelpTip from './HelpTip.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { PENALTY_KINDS, type ChangeRuleForm, type RaceForm } from './lib/profiles';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    /** The race profile's form. */
    race: RaceForm;
    /** The amount of a time or lap penalty in a cell, as the editor has it. */
    amountCell: Snippet<
      [kind: string, value: number | null, set: (value: number | null) => void, label: string]
    >;
    /** A cell a row does not use, as the editor has it. */
    notUsed: Snippet;
  }

  let { t, race = $bindable(), amountCell, notUsed }: Props = $props();

  /** A number input's value; `null` while empty or not a number. */
  function numberOf(input: HTMLInputElement): number | null {
    return Number.isNaN(input.valueAsNumber) ? null : input.valueAsNumber;
  }
</script>

{#snippet changeRuleRow(rule: ChangeRuleForm, label: string, min: number, step: string)}
  <tr>
    <th scope="row">{label}</th>
    <td>
      <input
        type="checkbox"
        bind:checked={rule.on}
        aria-label={`${label}: ${t('profiles.rule_on')}`}
      />
    </td>
    {#if rule.on}
      <td>
        <input
          type="number"
          {min}
          {step}
          aria-label={`${label}: ${t('profiles.rule_limit')}`}
          value={rule.limit ?? ''}
          oninput={(e) => (rule.limit = numberOf(e.currentTarget))}
        />
      </td>
      <td>
        <select bind:value={rule.then} aria-label={`${label}: ${t('profiles.change_rule.then')}`}>
          <option value="warn">{t('profiles.change_rule.warn')}</option>
          {#each PENALTY_KINDS as kind (kind)}
            <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
          {/each}
        </select>
      </td>
      {@render amountCell(rule.then, rule.amount, (v) => (rule.amount = v), label)}
    {:else}
      {@render notUsed()}
      {@render notUsed()}
      {@render notUsed()}
    {/if}
  </tr>
{/snippet}

<fieldset>
  <legend>{t('profiles.driver_changes')}</legend>
  <div class="with-help">
    <label class="check">
      <input type="checkbox" bind:checked={race.changePlanOn} />
      <span>{t('profiles.change_plan')}</span>
    </label>
    <HelpTip {t} topic={t('profiles.change_plan')} text={t('profiles.change_plan_hint')} />
  </div>
  {#if race.changePlanOn}
    <div class="pair">
      <label>
        <span>{t('profiles.change_every')}</span>
        <input
          type="number"
          min="0.1"
          step="any"
          value={race.changeEveryMin ?? ''}
          oninput={(e) => (race.changeEveryMin = numberOf(e.currentTarget))}
        />
      </label>
      <label>
        <span>{t('profiles.change_warn')}</span>
        <input
          type="number"
          min="0"
          step="1"
          value={race.changeWarnS ?? ''}
          oninput={(e) => (race.changeWarnS = numberOf(e.currentTarget))}
        />
      </label>
    </div>
  {/if}
  <div class="pair">
    <label>
      <span>{t('profiles.change_procedure')}</span>
      <select bind:value={race.changeProcedure}>
        {#each ['on_track', 'pit', 'power_off'] as const as kind (kind)}
          <option value={kind}>{t(`profiles.change_procedure.${kind}`)}</option>
        {/each}
      </select>
    </label>
    {#if race.changeProcedure === 'power_off'}
      <label>
        <span>{t('profiles.change_power_off_s')}</span>
        <input
          type="number"
          min="0.1"
          step="any"
          value={race.changeOffS ?? ''}
          oninput={(e) => (race.changeOffS = numberOf(e.currentTarget))}
        />
      </label>
    {/if}
  </div>
  <div class="table-frame fit whole-fields">
    <table class="rule-table">
      <thead>
        <tr>
          <th scope="col">{t('profiles.rule')}</th>
          <th scope="col">{t('profiles.rule_on')}</th>
          <th scope="col">{t('profiles.rule_limit')}</th>
          <th scope="col">{t('profiles.change_rule.then')}</th>
          <th scope="col">{t('profiles.penalty_amount')}</th>
        </tr>
      </thead>
      <tbody>
        {@render changeRuleRow(
          race.changeMinChanges,
          t('profiles.change_rule.min_changes'),
          1,
          '1',
        )}
        {@render changeRuleRow(
          race.changeMaxStint,
          t('profiles.change_rule.max_stint'),
          0.1,
          'any',
        )}
        {@render changeRuleRow(race.changeMinShare, t('profiles.change_rule.min_share'), 1, '1')}
      </tbody>
    </table>
  </div>
</fieldset>

<style>
  .rule-table th[scope='row'] {
    color: inherit;
    white-space: nowrap;
  }
</style>
