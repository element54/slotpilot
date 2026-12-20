<script lang="ts">
  // The penalties tab of the race profile editor: how a stop-and-go is
  // served, the catalogue of penalties and those given at once.

  import type { Snippet } from 'svelte';
  import HelpTip from './HelpTip.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { PENALTY_KINDS, type RaceForm } from './lib/profiles';
  import { MAX_PENALTY_NAME_CHARS } from './lib/penalties';
  import DeleteButton from './DeleteButton.svelte';
  import Plus from '@lucide/svelte/icons/plus';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    /** The race profile's form. */
    race: RaceForm;
    /** The amount of a time or lap penalty in a cell, as the editor has it. */
    amountCell: Snippet<
      [kind: string, value: number | null, set: (value: number | null) => void, label: string]
    >;
  }

  let { t, race = $bindable(), amountCell }: Props = $props();

  /** A number input's value; `null` while empty or not a number. */
  function numberOf(input: HTMLInputElement): number | null {
    return Number.isNaN(input.valueAsNumber) ? null : input.valueAsNumber;
  }
</script>

<fieldset>
  <legend>
    {t('penalties.title')}<HelpTip {t} text={t('profiles.penalties_hint')} />
  </legend>
  <div class="pair">
    <label>
      <span>{t('profiles.penalty_stand')}</span>
      <input
        type="number"
        min="0"
        step="0.1"
        value={race.penaltyStandS ?? ''}
        oninput={(e) => (race.penaltyStandS = numberOf(e.currentTarget))}
      />
    </label>
    <label>
      <span>{t('profiles.penalty_within')}</span>
      <input
        type="number"
        min="0"
        step="1"
        value={race.penaltyWithinLaps ?? ''}
        oninput={(e) => (race.penaltyWithinLaps = numberOf(e.currentTarget))}
      />
    </label>
    <label>
      <span>{t('profiles.penalty_replacement')}</span>
      <input
        type="number"
        min="0"
        step="0.1"
        value={race.penaltyReplacementS ?? ''}
        oninput={(e) => (race.penaltyReplacementS = numberOf(e.currentTarget))}
      />
    </label>
  </div>

  <h4>{t('penalties.catalog')}</h4>
  {#if race.penaltyCatalog.length > 0}
    <div class="table-frame whole-fields">
      <table class="rule-table">
        <thead>
          <tr>
            <th scope="col">{t('profiles.penalty_name')}</th>
            <th scope="col">{t('penalties.kind')}</th>
            <th scope="col">{t('profiles.penalty_amount')}</th>
            <th scope="col">
              <span class="visually-hidden">{t('profiles.penalty_remove')}</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {#each race.penaltyCatalog as named, index (index)}
            {@const label = named.name || `${t('penalties.catalog')} ${index + 1}`}
            <tr>
              <td>
                <input
                  type="text"
                  maxlength={MAX_PENALTY_NAME_CHARS}
                  aria-label={`${t('penalties.catalog')} ${index + 1}: ${t('profiles.penalty_name')}`}
                  bind:value={named.name}
                />
              </td>
              <td>
                <select bind:value={named.kind} aria-label={`${label}: ${t('penalties.kind')}`}>
                  {#each PENALTY_KINDS as kind (kind)}
                    <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
                  {/each}
                </select>
              </td>
              {@render amountCell(named.kind, named.amount, (v) => (named.amount = v), label)}
              <td>
                <div class="row-actions">
                  <DeleteButton
                    label={t('profiles.penalty_remove')}
                    onclick={() =>
                      (race.penaltyCatalog = race.penaltyCatalog.filter((_, i) => i !== index))}
                  />
                </div>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  <div>
    <button
      type="button"
      onclick={() =>
        (race.penaltyCatalog = [...race.penaltyCatalog, { name: '', kind: 'time', amount: 5 }])}
    >
      <Plus />{t('profiles.penalty_add')}
    </button>
  </div>

  <h4>
    {t('profiles.penalty_automatic')}<HelpTip {t} text={t('profiles.penalty_automatic_hint')} />
  </h4>
  <div class="table-frame fit whole-fields">
    <table class="rule-table">
      <thead>
        <tr>
          <th scope="col">{t('profiles.penalty_occasion')}</th>
          <th scope="col">{t('penalties.kind')}</th>
          <th scope="col">{t('profiles.penalty_amount')}</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <th scope="row">{t('profiles.penalty_false_start')}</th>
          <td>
            <select
              bind:value={race.penaltyFalseStart}
              aria-label={`${t('profiles.penalty_false_start')}: ${t('penalties.kind')}`}
            >
              <option value="none">{t('profiles.penalty_none')}</option>
              {#each PENALTY_KINDS as kind (kind)}
                <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
              {/each}
            </select>
          </td>
          {@render amountCell(
            race.penaltyFalseStart,
            race.penaltyFalseStartAmount,
            (v) => (race.penaltyFalseStartAmount = v),
            t('profiles.penalty_false_start'),
          )}
        </tr>
        <tr>
          <th scope="row">{t('profiles.penalty_chaos')}</th>
          <td>
            <select
              bind:value={race.penaltyChaos}
              aria-label={`${t('profiles.penalty_chaos')}: ${t('penalties.kind')}`}
            >
              <option value="none">{t('profiles.penalty_none')}</option>
              {#each PENALTY_KINDS as kind (kind)}
                <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
              {/each}
            </select>
          </td>
          {@render amountCell(
            race.penaltyChaos,
            race.penaltyChaosAmount,
            (v) => (race.penaltyChaosAmount = v),
            t('profiles.penalty_chaos'),
          )}
        </tr>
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
