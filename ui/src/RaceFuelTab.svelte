<script lang="ts">
  // The fuel tab of the race profile editor: the table of fuel and tires,
  // the driving style and the pit stops.

  import type { Snippet } from 'svelte';
  import HelpTip from './HelpTip.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import {
    PENALTY_KINDS,
    MAX_STYLE_FACTOR,
    fuelTireRows,
    rainDryFactorShown,
    styleShown,
    type FuelTireRow,
    remindersFromText,
    tidyReminders,
    type RaceForm,
  } from './lib/profiles';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    /** The race profile's form. */
    race: RaceForm;
    /** Whether saving was tried, so the fields show their problems. */
    raceTried: boolean;
    /** A number field with its label, as the editor has it. */
    simField: Snippet<
      [
        label: string,
        value: number | null,
        set: (v: number | null) => void,
        min?: number,
        max?: number,
      ]
    >;
    /** The amount of a time or lap penalty, as the editor has it. */
    amountInput: Snippet<
      [kind: string, value: number | null, set: (value: number | null) => void, label: string]
    >;
  }

  let { t, race = $bindable(), raceTried, simField, amountInput }: Props = $props();

  /** The rows of the fuel and tires table. */
  const rows = $derived(fuelTireRows(race));
  /** The reminder field being typed in, whose problem waits until it is
   * left (unless saving was tried). */
  let typingReminders = $state<string | null>(null);

  /** A number input's value; `null` while empty or not a number. */
  function numberOf(input: HTMLInputElement): number | null {
    return Number.isNaN(input.valueAsNumber) ? null : input.valueAsNumber;
  }
</script>

{#snippet remindersField(
  id: string,
  label: string,
  hint: string,
  value: string,
  set: (text: string) => void,
  problem: MessageKey,
)}
  <!-- Levels typed as `50, 25, 10`; tidied when left, marked while
       they are no list. -->
  {@const shown = remindersFromText(value) === null && (raceTried || typingReminders !== id)}
  <input
    {id}
    class="reminders"
    autocomplete="off"
    aria-label={label}
    placeholder={t('profiles.reminders_none')}
    aria-invalid={shown || undefined}
    aria-describedby={shown ? `${id}-problem` : undefined}
    {value}
    oninput={(e) => {
      typingReminders = id;
      set(e.currentTarget.value);
    }}
    onblur={(e) => {
      typingReminders = null;
      set(tidyReminders(e.currentTarget.value));
    }}
  />
  <HelpTip {t} topic={label} text={hint} />
  {#if shown}
    <small id="{id}-problem" class="error" role="alert">{t(problem)}</small>
  {/if}
{/snippet}
{#snippet shortNumber(
  label: string,
  value: number | null,
  set: (v: number | null) => void,
  min = 0,
  max?: number,
  step = 'any',
)}
  <input
    type="number"
    {min}
    {max}
    {step}
    aria-label={label}
    value={value ?? ''}
    oninput={(e) => set(numberOf(e.currentTarget))}
  />
{/snippet}
{#snippet supplyColumn(column: 'fuel' | 'tires', rows: FuelTireRow[])}
  <!-- A column of the fuel and tires table: on wide screens its cells
       sit in the grid beside the other column's (the fuel column's
       labels name the rows), on narrow ones it is a block of its own
       with its labels. -->
  {@const on = column === 'fuel' ? race.fuel : race.tires}
  {@const gridColumn = column === 'fuel' ? 2 : 3}
  <div class="supply-col {column}">
    <label class="check supply-head" style:grid-column={gridColumn}>
      {#if column === 'fuel'}
        <input type="checkbox" bind:checked={race.fuel} aria-label={t('profiles.fuel_on')} />
      {:else}
        <input type="checkbox" bind:checked={race.tires} aria-label={t('profiles.tires_on')} />
      {/if}
      <span>{t(column === 'fuel' ? 'profiles.fuel' : 'profiles.tires')}</span>
    </label>
    {#each rows as row, index (row)}
      {@const empty = !on && index > 0}
      {@const last = index === rows.length - 1}
      <span class="supply-label" class:empty class:off={!on} class:last style:grid-row={index + 2}>
        {t(`profiles.supply.${row}`)}
      </span>
      <div
        class="supply-cell inline-fields"
        class:empty
        class:last
        style:grid-row={index + 2}
        style:grid-column={gridColumn}
      >
        {#if on}
          {@render supplyCell(column, row)}
        {:else if index === 0}
          <span class="muted">
            {t(column === 'fuel' ? 'profiles.fuel_off' : 'profiles.tires_off')}
          </span>
        {/if}
      </div>
    {/each}
  </div>
{/snippet}
{#snippet supplyCell(column: 'fuel' | 'tires', row: FuelTireRow)}
  {#if column === 'fuel'}
    {#if row === 'consumption'}
      {@render shortNumber(
        t('profiles.fuel_consumption'),
        race.fuelConsumption,
        (v) => (race.fuelConsumption = v),
        0,
        100,
      )}
    {:else if row === 'reminders'}
      {@render remindersField(
        'fuel-reminders',
        t('profiles.fuel_reminders'),
        t('profiles.fuel_reminders_hint'),
        race.fuelReminders,
        (text) => (race.fuelReminders = text),
        'profiles.problem.fuel_reminders',
      )}
    {:else if row === 'level'}
      <span>{t('profiles.supply.low_from')}</span>
      <span class="group">
        {@render shortNumber(
          t('profiles.fuel_low'),
          race.fuelLow,
          (v) => (race.fuelLow = v),
          0,
          100,
        )}
        <span class="muted">%</span>
      </span>
    {:else if row === 'pit'}
      <select bind:value={race.fuelRefuel} aria-label={t('profiles.fuel_refuel')}>
        <option value="rate">{t('profiles.fuel_refuel.rate')}</option>
        <option value="amount">{t('profiles.fuel_refuel.amount')}</option>
        <option value="full">{t('profiles.fuel_refuel.full')}</option>
      </select>
      <HelpTip {t} topic={t('profiles.fuel_refuel')} text={t('profiles.fuel_refuel_hint')} />
      {#if race.fuelRefuel === 'rate'}
        <span class="group">
          {@render shortNumber(t('profiles.fuel_rate'), race.fuelRate, (v) => (race.fuelRate = v))}
          <span class="muted">%/s</span>
        </span>
      {:else if race.fuelRefuel === 'amount'}
        <span class="group">
          {@render shortNumber(
            t('profiles.fuel_amount'),
            race.fuelAmount,
            (v) => (race.fuelAmount = v),
            0,
            100,
          )}
          <span class="muted">%</span>
        </span>
      {/if}
      <span class="group">
        <span>{t('profiles.supply.after')}</span>
        {@render shortNumber(
          t('profiles.fuel_delay'),
          race.fuelDelayS,
          (v) => (race.fuelDelayS = v),
          0,
          undefined,
          '0.1',
        )}
        <span class="muted">{t('penalties.unit_seconds')}</span>
      </span>
    {:else if row === 'consequence'}
      <select bind:value={race.fuelEmpty} aria-label={t('profiles.fuel_empty')}>
        <option value="laps_do_not_count">
          {t('profiles.fuel_empty.laps_do_not_count')}
        </option>
        <option value="penalty">{t('profiles.fuel_empty.penalty')}</option>
      </select>
      {#if race.fuelEmpty === 'penalty'}
        <span class="group">
          {@render shortNumber(
            t('profiles.fuel_penalty'),
            race.fuelPenaltyS,
            (v) => (race.fuelPenaltyS = v),
          )}
          <span class="muted">{t('penalties.unit_seconds')}</span>
        </span>
      {/if}
    {:else if row === 'carried'}
      <label class="check">
        <input
          type="checkbox"
          bind:checked={race.fuelCarried}
          aria-label={t('profiles.fuel_carried')}
        />
        <span>{t('profiles.supply.carried_fuel')}</span>
      </label>
      <HelpTip {t} topic={t('profiles.fuel_carried')} text={t('profiles.fuel_carried_hint')} />
    {:else if row === 'style'}
      <label class="check">
        <input
          type="checkbox"
          bind:checked={race.styleFuel}
          aria-label={t('profiles.style_fuel')}
        />
        <span>{t('profiles.supply.style_fast')}</span>
      </label>
    {/if}
  {:else if row === 'consumption'}
    {@render shortNumber(
      t('profiles.tire_wear'),
      race.tireWear,
      (v) => (race.tireWear = v),
      0,
      100,
    )}
    {#if rainDryFactorShown(race)}
      <!-- Rain tires on a dry track wear faster: with rain only. -->
      <span class="group">
        <span>{t('profiles.supply.rain_dry')}</span>
        {@render shortNumber(
          t('profiles.tire_rain_dry_factor'),
          race.tireRainDryFactor,
          (v) => (race.tireRainDryFactor = v),
          1,
          10,
        )}
        <span class="muted">×</span>
      </span>
    {/if}
  {:else if row === 'reminders'}
    {@render remindersField(
      'tire-reminders',
      t('profiles.tire_reminders'),
      t('profiles.tire_reminders_hint'),
      race.tireReminders,
      (text) => (race.tireReminders = text),
      'profiles.problem.tire_reminders',
    )}
  {:else if row === 'level'}
    <span>{t('profiles.supply.worn_below')}</span>
    <span class="group">
      {@render shortNumber(
        t('profiles.tire_worn_level'),
        race.tireWornLevel,
        (v) => (race.tireWornLevel = v),
        0,
        100,
      )}
      <span class="muted">%</span>
    </span>
  {:else if row === 'pit'}
    {#if race.rain}
      <!-- With rain the change time is the rain tab's, with or without wear. -->
      <span class="muted">{t('profiles.supply.change_in_rain')}</span>
    {:else}
      <span>{t('profiles.supply.change_takes')}</span>
      <span class="group">
        {@render shortNumber(
          t('profiles.tire_change'),
          race.tireChangeS,
          (v) => (race.tireChangeS = v),
        )}
        <span class="muted">{t('penalties.unit_seconds')}</span>
      </span>
    {/if}
  {:else if row === 'consequence'}
    <select bind:value={race.tireWorn} aria-label={t('profiles.tire_worn')}>
      <option value="rising_penalty">{t('profiles.tire_worn.rising_penalty')}</option>
      <option value="laps_do_not_count">
        {t('profiles.tire_worn.laps_do_not_count')}
      </option>
      <option value="penalty">{t('profiles.tire_worn.penalty')}</option>
    </select>
    {#if race.tireWorn === 'penalty'}
      <span class="group">
        {@render shortNumber(
          t('profiles.tire_penalty'),
          race.tirePenaltyS,
          (v) => (race.tirePenaltyS = v),
        )}
        <span class="muted">{t('penalties.unit_seconds')}</span>
      </span>
    {:else if race.tireWorn === 'rising_penalty'}
      <span class="group">
        {@render shortNumber(
          t('profiles.tire_rising_at_level'),
          race.tireRisingAtLevelS,
          (v) => (race.tireRisingAtLevelS = v),
        )}
        <span class="muted">{t('penalties.unit_seconds')}</span>
      </span>
      <span class="group">
        <span>{t('profiles.supply.up_to')}</span>
        {@render shortNumber(
          t('profiles.tire_rising_at_zero'),
          race.tireRisingAtZeroS,
          (v) => (race.tireRisingAtZeroS = v),
        )}
        <span class="muted">{t('profiles.supply.at_zero')}</span>
      </span>
    {/if}
  {:else if row === 'carried'}
    <label class="check">
      <input
        type="checkbox"
        bind:checked={race.tireCarried}
        aria-label={t('profiles.tire_carried')}
      />
      <span>{t('profiles.tires')}</span>
    </label>
    <HelpTip {t} topic={t('profiles.tire_carried')} text={t('profiles.tire_carried_hint')} />
  {:else if row === 'style'}
    <label class="check">
      <input
        type="checkbox"
        bind:checked={race.styleTires}
        aria-label={t('profiles.style_tires')}
      />
      <span>{t('profiles.supply.style_fast')}</span>
    </label>
  {/if}
{/snippet}

<fieldset>
  <legend>
    {t('profiles.fuel_tires')}<HelpTip {t} text={t('profiles.fuel_tires_hint')} />
  </legend>
  <div class="table-frame supply">
    <div class="supply-grid">
      <span class="supply-corner" aria-hidden="true"></span>
      {@render supplyColumn('fuel', rows)}
      {@render supplyColumn('tires', rows)}
    </div>
  </div>
  {#if styleShown(race)}
    <fieldset class="inset">
      <legend>
        {t('profiles.style')}<HelpTip {t} text={t('profiles.style_hint')} />
      </legend>
      <div class="pair">
        <label>
          <span>{t('profiles.style_reference')}</span>
          <select bind:value={race.styleReference}>
            <option value="own_best">{t('profiles.style_reference.own_best')}</option>
            <option value="fastest_of_all">
              {t('profiles.style_reference.fastest_of_all')}
            </option>
          </select>
        </label>
        {@render simField(
          t('profiles.style_fast_factor'),
          race.styleFastFactor,
          (v) => (race.styleFastFactor = v),
          0,
          MAX_STYLE_FACTOR,
        )}
      </div>
      <div class="pair">
        {@render simField(
          t('profiles.style_slow_percent'),
          race.styleSlowPercent,
          (v) => (race.styleSlowPercent = v),
          0,
          100,
        )}
        {@render simField(
          t('profiles.style_slow_factor'),
          race.styleSlowFactor,
          (v) => (race.styleSlowFactor = v),
          0,
          MAX_STYLE_FACTOR,
        )}
      </div>
    </fieldset>
  {/if}
</fieldset>
<fieldset>
  <legend>
    {t('profiles.pit_stops')}<HelpTip {t} text={t('profiles.pit_stops_hint')} />
  </legend>
  <div class="inline-fields">
    <span>{t('profiles.pit_counts_from')}</span>
    <span class="group">
      {@render shortNumber(
        t('profiles.pit_min_stand'),
        race.pitMinStandS,
        (v) => (race.pitMinStandS = v),
        0.001,
      )}
      <span class="muted">{t('penalties.unit_seconds')}</span>
    </span>
  </div>
  <div class="inline-fields">
    <label class="check">
      <input type="checkbox" bind:checked={race.pitMaxOn} />
      <span>{t('profiles.pit_max_on')}</span>
    </label>
    {#if race.pitMaxOn}
      <span class="group">
        {@render shortNumber(
          t('profiles.pit_max'),
          race.pitMax,
          (v) => (race.pitMax = v),
          1,
          undefined,
          '1',
        )}
        <span>{t('profiles.pit_stops_then')}</span>
      </span>
      <select bind:value={race.pitMaxThen} aria-label={t('profiles.pit_max_then')}>
        <option value="no_refuel">{t('profiles.pit_no_refuel')}</option>
        {#each PENALTY_KINDS as kind (kind)}
          <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
        {/each}
      </select>
      {@render amountInput(
        race.pitMaxThen,
        race.pitMaxAmount,
        (v) => (race.pitMaxAmount = v),
        t('profiles.pit_max_on'),
      )}
    {/if}
  </div>
  <div class="inline-fields">
    <label class="check">
      <input type="checkbox" bind:checked={race.pitMinOn} />
      <span>{t('profiles.pit_min_on')}</span>
    </label>
    {#if race.pitMinOn}
      <span class="group">
        <span>{t('profiles.pit_at_least')}</span>
        {@render shortNumber(
          t('profiles.pit_min'),
          race.pitMin,
          (v) => (race.pitMin = v),
          1,
          undefined,
          '1',
        )}
      </span>
      <span>{t('profiles.pit_min_penalty')}</span>
      <select bind:value={race.pitMinPenalty} aria-label={t('profiles.pit_min_penalty')}>
        {#each PENALTY_KINDS as kind (kind)}
          <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
        {/each}
      </select>
      {@render amountInput(
        race.pitMinPenalty,
        race.pitMinAmount,
        (v) => (race.pitMinAmount = v),
        t('profiles.pit_min_on'),
      )}
    {/if}
  </div>
</fieldset>

<style>
  /* The table of fuel and tires: row labels, then a column each, whose
     headings switch them on; on narrow screens the columns stack, each
     with its own labels. */
  .supply {
    container-type: inline-size;
  }

  .supply-grid {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr) minmax(0, 1fr);
  }

  .supply-col {
    display: contents;
  }

  .supply-corner,
  .supply-head,
  .supply-label,
  .supply-cell {
    padding: 8px 12px;
    border-bottom: 1px solid var(--border);
  }

  .supply-corner,
  .supply-head {
    grid-row: 1;
  }

  .supply-corner,
  .supply-label {
    grid-column: 1;
  }

  .supply-head {
    font-weight: 600;
  }

  .supply-label {
    align-self: stretch;
    display: flex;
    align-items: center;
    color: var(--muted);
    font-size: var(--text-md);
    font-weight: 600;
    white-space: nowrap;
  }

  .supply-col.tires .supply-label {
    display: none;
  }

  .supply-cell .error {
    flex-basis: 100%;
  }

  /* A list of levels: "50, 25, 10". */
  .reminders {
    --field-width: 12em;
  }

  .supply .last {
    border-bottom: none;
  }

  .group {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  @container (max-width: 720px) {
    .supply-grid {
      display: flex;
      flex-direction: column;
    }

    .supply-col {
      display: flex;
      flex-direction: column;
    }

    .supply-col.tires {
      border-top: 1px solid var(--border);
    }

    .supply-corner,
    .supply .empty,
    .supply-label.off {
      display: none;
    }

    .supply-col.tires .supply-label {
      display: flex;
    }

    .supply-col .supply-label.empty,
    .supply-col .supply-label.off {
      display: none;
    }

    .supply-label,
    .supply-cell {
      border-bottom: none;
    }

    .supply-label {
      padding-bottom: 0;
    }
  }

  /* The fields of one setting under a table, e.g. the driving style. */
  fieldset.inset {
    background: var(--bg);
  }
</style>
