<script lang="ts">
  // The race profile editor: its tabs (general, race, practice, races in
  // heats, fuel, rain, start lights, penalties, driver changes) and the
  // problems of the form. The page loads and saves the profile.

  import HelpTip from './HelpTip.svelte';
  import ScaleInput from './ScaleInput.svelte';
  import type { Api } from './lib/api';
  import type { DeviceStatus } from './lib/protocol';
  import { onControlUnit } from './lib/controller';
  import { modeHint } from './lib/startModes';
  import { formatNumber } from './lib/format';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import {
    MAX_LANES,
    LANE_OFF_DELAY_MAX_S,
    RACE_TABS,
    startModeChoices,
    chooseMeeting,
    chooseRaceFormat,
    knockoutRace,
    endsWithMetreLap,
    knocksOut,
    PURSUIT_MAX_GAP_S,
    pursuitAllowed,
    raceFormat,
    chooseRaceClock,
    pausesCostLaps,
    rainChances,
    type RaceTab,
    type StartModeChoice,
    type Problem,
    type RaceForm,
  } from './lib/profiles';
  import Tabs from './Tabs.svelte';
  import EditorPanel from './EditorPanel.svelte';
  import type { EditorForm } from './lib/editorForm.svelte';
  import RaceFuelTab from './RaceFuelTab.svelte';
  import RacePenaltiesTab from './RacePenaltiesTab.svelte';
  import RaceChangesTab from './RaceChangesTab.svelte';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** The devices of the chosen track profile as the service reports
     * them, for the start lights that show a start mode. */
    devices: DeviceStatus[];
    /** The editor's heading. */
    title: string;
    /** The form as filled, to ask before its changes are lost. */
    form: EditorForm;
    /** Saves the profile; true if it did. */
    onsave: () => Promise<boolean>;
    /** Goes back to the table. */
    onback: () => void;
    /** The race profile's form. */
    race: RaceForm;
    /** The tab shown. */
    raceTab: RaceTab;
    /** Whether saving was tried, so the form shows its problems. */
    raceTried: boolean;
    /** What keeps the form from being saved. */
    raceIssues: Problem[];
  }

  let {
    api,
    t,
    language,
    devices,
    title,
    form,
    onsave,
    onback,
    race = $bindable(),
    raceTab = $bindable(),
    raceTried,
    raceIssues,
  }: Props = $props();

  /** Whether the chosen track's main device is a Carrera Control Unit:
   * its own start lights count down at every start and resume, and it
   * switches no single lane's power, so the start modes, pursuit starts
   * and lanes off at the finish are hidden (and kept as they are). */
  const controlUnit = $derived(onControlUnit(devices));

  /** A number input's value; `null` while empty or not a number. */
  function numberOf(input: HTMLInputElement): number | null {
    return Number.isNaN(input.valueAsNumber) ? null : input.valueAsNumber;
  }

  function problemText(problem: Problem): string {
    return t(problem.key, problem.params);
  }
</script>

{#snippet knockoutFields(form: RaceForm)}
  <div class="pair">
    <div class="labelled">
      <span class="with-help">
        <label for="race-knockout-every">{t('profiles.knockout_every')}</label>
        <HelpTip {t} topic={t('profiles.knockout_every')} text={t('profiles.knockout_hint')} />
      </span>
      <select id="race-knockout-every" bind:value={form.knockoutEvery}>
        <option value="laps">{t('profiles.knockout_every.laps')}</option>
        <option value="time">{t('profiles.knockout_every.time')}</option>
      </select>
    </div>
    {#if form.knockoutEvery === 'laps'}
      <label>
        <span>{t('profiles.knockout_laps')}</span>
        <input
          type="number"
          min="1"
          step="1"
          value={form.knockoutLaps ?? ''}
          oninput={(e) => (form.knockoutLaps = numberOf(e.currentTarget))}
        />
      </label>
      <label>
        <span>{t('profiles.knockout_warn_laps')}</span>
        <input
          type="number"
          min="0"
          step="1"
          value={form.knockoutWarnLaps ?? ''}
          oninput={(e) => (form.knockoutWarnLaps = numberOf(e.currentTarget))}
        />
      </label>
    {:else}
      <label>
        <span>{t('profiles.knockout_min')}</span>
        <input
          type="number"
          min="0"
          step="any"
          value={form.knockoutMin ?? ''}
          oninput={(e) => (form.knockoutMin = numberOf(e.currentTarget))}
        />
      </label>
      <label>
        <span>{t('profiles.knockout_warn_s')}</span>
        <input
          type="number"
          min="0"
          step="1"
          value={form.knockoutWarnS ?? ''}
          oninput={(e) => (form.knockoutWarnS = numberOf(e.currentTarget))}
        />
      </label>
    {/if}
  </div>
{/snippet}

{#snippet notUsed()}
  <td class="not-used">–</td>
{/snippet}

{#snippet amountCell(
  kind: string,
  value: number | null,
  set: (value: number | null) => void,
  label: string,
)}
  <!-- How much of a time or lap penalty; other kinds have no amount. -->
  {#if kind === 'time' || kind === 'laps'}
    <td>{@render amountInput(kind, value, set, label)}</td>
  {:else}
    {@render notUsed()}
  {/if}
{/snippet}

{#snippet amountInput(
  kind: string,
  value: number | null,
  set: (value: number | null) => void,
  label: string,
)}
  <!-- The amount of a time or lap penalty with its unit; nothing for other
       kinds. -->
  {#if kind === 'time' || kind === 'laps'}
    <span class="amount-cell">
      <input
        type="number"
        min="0"
        step={kind === 'time' ? 'any' : '1'}
        aria-label={`${label}: ${t('profiles.penalty_amount')}`}
        value={value ?? ''}
        oninput={(e) => set(numberOf(e.currentTarget))}
      />
      <span class="muted">
        {kind === 'time' ? t('penalties.unit_seconds') : t('penalties.unit_laps')}
      </span>
    </span>
  {/if}
{/snippet}

<EditorPanel {t} {title} {form} {onsave} {onback} wide novalidate>
  <p class="hint">{t('profiles.applies_later')}</p>
  <Tabs
    tabs={RACE_TABS.map((id) => ({ id, label: t(`profiles.race_tab.${id}`) }))}
    bind:selected={raceTab}
    label={t('profiles.race_tabs')}
    id="race"
  >
    <div class="tab-body">
      {#snippet simField(
        label: string,
        value: number | null,
        set: (v: number | null) => void,
        min = 0,
        max?: number,
      )}
        <label>
          <span>{label}</span>
          <input
            type="number"
            {min}
            {max}
            step="any"
            value={value ?? ''}
            oninput={(e) => set(numberOf(e.currentTarget))}
          />
        </label>
      {/snippet}
      {#if raceTab === 'general'}
        <label>
          <span>{t('profiles.name')}</span>
          <input bind:value={race.name} autocomplete="off" />
        </label>
        <div class="combo-labelled">
          <label for="race-scale">{t('profiles.scale')}</label>
          <ScaleInput
            {t}
            id="race-scale"
            bind:value={race.scale}
            placeholder={t('profiles.scale_hint')}
            loadCars={() => api.cars()}
            checked={raceTried}
          />
        </div>
        <div class="with-help">
          <label class="check">
            <input type="checkbox" bind:checked={race.bounceNotice} />
            <span>{t('profiles.bounce_notice')}</span>
          </label>
          <HelpTip
            {t}
            topic={t('profiles.bounce_notice')}
            text={t('profiles.bounce_notice_hint')}
          />
        </div>
        <div class="with-help">
          <label class="check">
            <input type="checkbox" bind:checked={race.startWhenReady} />
            <span>{t('profiles.start_when_ready')}</span>
          </label>
          <HelpTip
            {t}
            topic={t('profiles.start_when_ready')}
            text={t('profiles.start_when_ready_hint')}
          />
        </div>
      {:else if raceTab === 'race'}
        <fieldset>
          <legend>{t('kind.race')}</legend>
          <div class="pair">
            <label>
              <span>{t('profiles.mode')}</span>
              <select
                bind:value={() => raceFormat(race), (format) => chooseRaceFormat(race, format)}
              >
                <option value="laps">{t('profiles.mode.laps')}</option>
                <option value="time">{t('profiles.mode.time')}</option>
                {#if race.meeting === 'none'}
                  <option value="knockout">{t('profiles.mode.knockout')}</option>
                {/if}
              </select>
            </label>
            {#if knockoutRace(race)}
              <!-- No length: it ends when one driver is left. -->
            {:else if race.mode === 'laps'}
              <label>
                <span>{t('profiles.laps')}</span>
                <input
                  type="number"
                  min="1"
                  step="1"
                  value={race.laps ?? ''}
                  oninput={(e) => (race.laps = numberOf(e.currentTarget))}
                />
              </label>
            {:else}
              <label>
                <span>{t('profiles.duration_min')}</span>
                <input
                  type="number"
                  min="0"
                  step="any"
                  value={race.durationMin ?? ''}
                  oninput={(e) => (race.durationMin = numberOf(e.currentTarget))}
                />
              </label>
            {/if}
          </div>
          {#if knocksOut(race)}
            <!-- A knock-out race places by going out; a knock-out final's
                 fields are with the heats. -->
            {#if knockoutRace(race)}{@render knockoutFields(race)}{/if}
          {:else if race.meeting !== 'bracket'}
            <div class="labelled">
              <span class="with-help">
                <label for="race-ranking">{t('profiles.ranking')}</label>
                {#if race.ranking === 'consistency'}<HelpTip
                    {t}
                    topic={t('profiles.ranking')}
                    text={t('profiles.ranking.consistency_hint')}
                  />{/if}
              </span>
              <select id="race-ranking" bind:value={race.ranking}>
                <option value="distance">{t('profiles.ranking.distance')}</option>
                <option value="consistency">{t('profiles.ranking.consistency')}</option>
              </select>
            </div>
          {/if}
          {#if race.mode === 'time' && !knockoutRace(race)}
            <div class="labelled">
              <span class="with-help">
                <label for="race-time-end">{t('profiles.time_end')}</label>
                <HelpTip {t} topic={t('profiles.time_end')} text={t('profiles.time_end.hint')} />
              </span>
              <select id="race-time-end" bind:value={race.timeEnd}>
                <option value="finish_lap">{t('profiles.time_end.finish_lap')}</option>
                <option value="metre_lap">{t('profiles.time_end.metre_lap')}</option>
              </select>
            </div>
          {/if}
          {#if endsWithMetreLap(race)}
            <!-- The finish is kept, but has no effect. -->
            <p class="hint">{t('profiles.time_end.no_finish')}</p>
          {:else if !knockoutRace(race)}
            <label>
              <span>{t('profiles.finish')}</span>
              <select bind:value={race.finish}>
                <option value="each_driver">{t('profiles.finish.each_driver')}</option>
                <option value="after_leader">{t('profiles.finish.after_leader')}</option>
              </select>
            </label>
          {/if}
          {#if controlUnit}
            <p class="hint">{t('profiles.carrera_cu.power_note')}</p>
          {/if}
          {#if pursuitAllowed(race) && !controlUnit}
            <!-- Only a lap race of one run by distance; under another
                 format the choice is kept but not written. -->
            <div class="with-help">
              <label class="check">
                <input type="checkbox" bind:checked={race.pursuit} />
                <span>{t('profiles.pursuit')}</span>
              </label>
              <HelpTip {t} topic={t('profiles.pursuit')} text={t('profiles.pursuit.hint')} />
            </div>
            {#if race.pursuit}
              <div class="pair">
                <label>
                  <span>{t('profiles.pursuit.order')}</span>
                  <select bind:value={race.pursuitOrder}>
                    <option value="pursuit">{t('profiles.pursuit.order.pursuit')}</option>
                    <option value="handicap">{t('profiles.pursuit.order.handicap')}</option>
                  </select>
                </label>
                <label>
                  <span>{t('profiles.pursuit.max_gap')}</span>
                  <input
                    type="number"
                    min="0"
                    max={PURSUIT_MAX_GAP_S}
                    step="any"
                    value={race.pursuitMaxGapS ?? ''}
                    oninput={(e) => (race.pursuitMaxGapS = numberOf(e.currentTarget))}
                  />
                </label>
              </div>
            {/if}
          {/if}
          {#if !controlUnit}
            <div class="with-help">
              <label class="check">
                <input type="checkbox" bind:checked={race.laneOffOn} />
                <span>{t('profiles.lane_off')}</span>
              </label>
              <HelpTip {t} topic={t('profiles.lane_off')} text={t('profiles.lane_off_hint')} />
            </div>
          {/if}
          {#if race.laneOffOn && !controlUnit}
            <label>
              <span>{t('profiles.lane_off_delay')}</span>
              <input
                type="number"
                min="0"
                max={LANE_OFF_DELAY_MAX_S}
                step="0.1"
                value={race.laneOffDelayS ?? ''}
                oninput={(e) => (race.laneOffDelayS = numberOf(e.currentTarget))}
              />
            </label>
          {/if}
        </fieldset>
        <fieldset>
          <legend>{t('profiles.pause')}</legend>
          <div class="pair">
            <label>
              <span>{t('profiles.running_lap')}</span>
              <select bind:value={race.runningLap}>
                <option value="continue">{t('profiles.running_lap.continue')}</option>
                <option value="restart">{t('profiles.running_lap.restart')}</option>
              </select>
            </label>
            <label>
              <span>{t('profiles.race_clock')}</span>
              <select bind:value={() => race.raceClock, (clock) => chooseRaceClock(race, clock)}>
                <option value="runs">{t('profiles.race_clock.runs')}</option>
                <option value="stops">{t('profiles.race_clock.stops')}</option>
              </select>
            </label>
          </div>
          {#if pausesCostLaps(race)}
            <p class="hint">{t('profiles.race_clock_heats_hint')}</p>
          {/if}
        </fieldset>
      {:else if raceTab === 'practice'}
        <fieldset>
          <legend>{t('kind.practice')}</legend>
          <label>
            <span>{t('profiles.practice_ranking')}</span>
            <select bind:value={race.practiceRanking}>
              <option value="best_lap">{t('profiles.ranking.best_lap')}</option>
              <option value="laps">{t('profiles.ranking.laps')}</option>
            </select>
          </label>
          <label class="check">
            <input type="checkbox" bind:checked={race.practiceLimited} />
            <span>{t('profiles.practice_limited')}</span>
          </label>
          {#if race.practiceLimited}
            <label>
              <span>{t('profiles.practice_limit_min')}</span>
              <input
                type="number"
                min="0"
                step="any"
                value={race.practiceLimitMin ?? ''}
                oninput={(e) => (race.practiceLimitMin = numberOf(e.currentTarget))}
              />
            </label>
          {/if}
        </fieldset>
        <fieldset>
          <legend>{t('kind.qualifying')}</legend>
          <div class="pair">
            <label>
              <span>{t('profiles.qualifying_length')}</span>
              <select bind:value={race.qualifyingMode}>
                <option value="time">{t('profiles.duration_min')}</option>
                <option value="laps">{t('profiles.laps')}</option>
              </select>
            </label>
            {#if race.qualifyingMode === 'laps'}
              <label>
                <span>{t('profiles.laps')}</span>
                <input
                  type="number"
                  min="1"
                  step="1"
                  value={race.qualifyingLaps ?? ''}
                  oninput={(e) => (race.qualifyingLaps = numberOf(e.currentTarget))}
                />
              </label>
            {:else}
              <label>
                <span>{t('profiles.duration_min')}</span>
                <input
                  type="number"
                  min="0"
                  step="any"
                  value={race.qualifyingDurationMin ?? ''}
                  oninput={(e) => (race.qualifyingDurationMin = numberOf(e.currentTarget))}
                />
              </label>
            {/if}
          </div>
          <div class="pair">
            <div class="labelled">
              <span class="with-help">
                <label for="race-qualifying-format">{t('profiles.qualifying_format')}</label>
                <HelpTip
                  {t}
                  topic={t('profiles.qualifying_format')}
                  text={t(`profiles.format.${race.qualifyingFormat}_hint`)}
                />
              </span>
              <select id="race-qualifying-format" bind:value={race.qualifyingFormat}>
                <option value="simultaneous">{t('profiles.format.simultaneous')}</option>
                <option value="every_lane">{t('profiles.format.every_lane')}</option>
                <option value="one_at_a_time">{t('profiles.format.one_at_a_time')}</option>
              </select>
            </div>
            {#if race.qualifyingFormat === 'one_at_a_time'}
              <label>
                <span>{t('profiles.qualifying_lane')}</span>
                <input
                  type="number"
                  min="1"
                  max={MAX_LANES}
                  step="1"
                  value={race.qualifyingLane ?? ''}
                  oninput={(e) => (race.qualifyingLane = numberOf(e.currentTarget))}
                />
              </label>
            {/if}
          </div>
        </fieldset>
      {:else if raceTab === 'meeting'}
        <fieldset>
          <legend>{t('profiles.meeting')}</legend>
          <div class="labelled">
            <span class="with-help">
              <label for="race-meeting">{t('profiles.meeting_format')}</label>
              {#if race.meeting === 'bracket'}<HelpTip
                  {t}
                  topic={t('profiles.meeting_format')}
                  text={t('profiles.meeting_bracket_hint')}
                />{/if}
            </span>
            <select
              id="race-meeting"
              bind:value={() => race.meeting, (meeting) => chooseMeeting(race, meeting)}
            >
              <option value="none">{t('profiles.meeting.none')}</option>
              <option value="rotation">{t('profiles.meeting.rotation')}</option>
              <option value="heats_and_final">{t('profiles.meeting.heats_and_final')}</option>
              <option value="bracket">{t('profiles.meeting.bracket')}</option>
            </select>
          </div>
          {#if race.meeting === 'rotation'}
            <div class="labelled">
              <span class="with-help">
                <label for="race-meeting-rotation">{t('profiles.meeting_rotation')}</label>
                <HelpTip
                  {t}
                  topic={t('profiles.meeting_rotation')}
                  text={t('profiles.meeting_rotation_hint')}
                />
              </span>
              <select id="race-meeting-rotation" bind:value={race.meetingRotation}>
                <option value="sequential">{t('profiles.rotation.sequential')}</option>
                <option value="alternating">{t('profiles.rotation.alternating')}</option>
              </select>
            </div>
          {:else if race.meeting === 'heats_and_final'}
            <div class="pair">
              <label>
                <span>{t('profiles.meeting_seeding')}</span>
                <select bind:value={race.meetingSeeding}>
                  <option value="consecutive">{t('profiles.seeding.consecutive')}</option>
                  <option value="spread">{t('profiles.seeding.spread')}</option>
                </select>
              </label>
              <label>
                <span>{t('profiles.meeting_heat_rotation')}</span>
                <select bind:value={race.meetingHeatRotation}>
                  <option value="none">{t('profiles.rotation.none')}</option>
                  <option value="sequential">{t('profiles.rotation.sequential')}</option>
                  <option value="alternating">{t('profiles.rotation.alternating')}</option>
                </select>
              </label>
            </div>
            <label class="check">
              <input type="checkbox" bind:checked={race.meetingFinalistsLimited} />
              <span>{t('profiles.meeting_finalists_limited')}</span>
            </label>
            <div class="pair">
              {#if race.meetingFinalistsLimited}
                <label>
                  <span>{t('profiles.meeting_finalists')}</span>
                  <input
                    type="number"
                    min="1"
                    max={MAX_LANES}
                    step="1"
                    value={race.meetingFinalists ?? ''}
                    oninput={(e) => (race.meetingFinalists = numberOf(e.currentTarget))}
                  />
                </label>
              {/if}
              <label>
                <span>{t('profiles.meeting_final_rotation')}</span>
                <select bind:value={race.meetingFinalRotation}>
                  <option value="none">{t('profiles.final_rotation.none')}</option>
                  <option value="sequential">{t('profiles.rotation.sequential')}</option>
                  <option value="alternating">{t('profiles.rotation.alternating')}</option>
                </select>
              </label>
            </div>
            <div class="with-help">
              <label class="check">
                <input type="checkbox" bind:checked={race.knockout} />
                <span>{t('profiles.knockout_final')}</span>
              </label>
              <HelpTip
                {t}
                topic={t('profiles.knockout_final')}
                text={t('profiles.knockout_final_hint')}
              />
            </div>
            {#if race.knockout}
              {@render knockoutFields(race)}
            {/if}
          {/if}
        </fieldset>
      {:else if raceTab === 'fuel'}
        <RaceFuelTab {t} bind:race {raceTried} {simField} {amountInput} />
      {:else if raceTab === 'rain'}
        <fieldset>
          <legend>{t('profiles.rain')}<HelpTip {t} text={t('profiles.rain_hint')} /></legend>
          <label class="check">
            <input type="checkbox" bind:checked={race.rain} />
            <span>{t('profiles.rain_on')}</span>
          </label>
          {#if race.rain}
            <div class="pair">
              {@render simField(
                t('profiles.rain_warning'),
                race.rainWarningS,
                (v) => (race.rainWarningS = v),
              )}
            </div>
            <div class="with-help">
              <label class="check">
                <input type="checkbox" bind:checked={race.rainRandom} />
                <span>{t('profiles.rain_random')}</span>
              </label>
              <HelpTip
                {t}
                topic={t('profiles.rain_random')}
                text={t('profiles.rain_random_hint')}
              />
            </div>
            {#if race.rainRandom}
              <div class="pair">
                {@render simField(
                  t('profiles.rain_average_dry'),
                  race.rainAverageDryMin,
                  (v) => (race.rainAverageDryMin = v),
                )}
                {@render simField(
                  t('profiles.rain_shortest_dry'),
                  race.rainShortestDryMin,
                  (v) => (race.rainShortestDryMin = v),
                )}
              </div>
              <div class="pair">
                {@render simField(
                  t('profiles.rain_average'),
                  race.rainAverageMin,
                  (v) => (race.rainAverageMin = v),
                )}
                {@render simField(
                  t('profiles.rain_shortest'),
                  race.rainShortestMin,
                  (v) => (race.rainShortestMin = v),
                )}
              </div>
              <div class="table-frame compact fit">
                <table>
                  <caption>
                    {t('profiles.rain_chance')}<HelpTip
                      {t}
                      topic={t('profiles.rain_chance')}
                      text={t('profiles.rain_chance_hint')}
                    />
                  </caption>
                  <thead>
                    <tr>
                      <th>{t('profiles.rain_chance.length')}</th>
                      <th class="num">{t('profiles.rain_chance.column')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each rainChances(race) as { minutes, own, percent } (minutes)}
                      <tr>
                        <td>
                          {t(own ? 'profiles.rain_chance.own' : 'profiles.rain_chance.minutes', {
                            minutes: formatNumber(minutes, language, 2, { upTo: true }),
                          })}
                        </td>
                        <td class="num">
                          {percent === null ? '–' : t('profiles.rain_chance.percent', { percent })}
                        </td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
            {/if}
          {/if}
          {#if race.rain}
            <!-- Every lane has a tire type with rain, with and without
                 tire wear (whose fields are in the fuel tab). -->
            <h4>
              {t('profiles.rain_tires')}<HelpTip {t} text={t('profiles.rain_tires_hint')} />
            </h4>
            <div class="pair">
              {@render simField(
                t('profiles.tire_change'),
                race.tireChangeS,
                (v) => (race.tireChangeS = v),
              )}
              {@render simField(
                t('profiles.tire_wrong_type'),
                race.tireWrongTypeS,
                (v) => (race.tireWrongTypeS = v),
              )}
            </div>
          {/if}
        </fieldset>
      {:else if raceTab === 'lights'}
        <fieldset>
          <legend>{t('profiles.lights')}<HelpTip {t} text={t('profiles.lights_hint')} /></legend>
          {#if controlUnit}
            <p class="hint">{t('profiles.carrera_cu.lights_note')}</p>
          {:else}
            <label class="check">
              <input type="checkbox" bind:checked={race.startLights} />
              <span>{t('profiles.lights_on')}</span>
            </label>
          {/if}
          {#if race.startLights && !controlUnit}
            {#snippet lightHint(mode: StartModeChoice)}
              {@const hint = modeHint(mode, devices, t)}
              {#if hint}<p class="hint">{hint}</p>{/if}
            {/snippet}
            <label>
              <span>{t('profiles.lights_race')}</span>
              <select bind:value={race.lightsRace}>
                {#each startModeChoices('race') as mode (mode)}
                  <option value={mode}>{t(`profiles.start_mode.${mode}`)}</option>
                {/each}
              </select>
            </label>
            {@render lightHint(race.lightsRace)}
            <label>
              <span>{t('profiles.lights_qualifying')}</span>
              <select bind:value={race.lightsQualifying}>
                {#each startModeChoices('qualifying') as mode (mode)}
                  <option value={mode}>{t(`profiles.start_mode.${mode}`)}</option>
                {/each}
              </select>
            </label>
            {@render lightHint(race.lightsQualifying)}
            <label>
              <span>{t('profiles.lights_resume')}</span>
              <select bind:value={race.lightsResume}>
                {#each startModeChoices('resume') as mode (mode)}
                  <option value={mode}>{t(`profiles.start_mode.${mode}`)}</option>
                {/each}
              </select>
            </label>
            {@render lightHint(race.lightsResume)}
            <div class="with-help">
              <label class="check">
                <input type="checkbox" bind:checked={race.lightsPower} />
                <span>{t('profiles.lights_power')}</span>
              </label>
              <HelpTip
                {t}
                topic={t('profiles.lights_power')}
                text={t('profiles.lights_power_hint')}
              />
            </div>
            <label>
              <span>{t('profiles.lights_false_start')}</span>
              <select bind:value={race.lightsFalseStart}>
                <option value="abort">{t('profiles.lights_false_start.abort')}</option>
                <option value="report">{t('profiles.lights_false_start.report')}</option>
              </select>
            </label>
            {#if race.lightsResume !== 'none'}
              <div class="labelled">
                <span class="with-help">
                  <label for="race-lights-roll-out">{t('profiles.lights_roll_out')}</label>
                  <HelpTip
                    {t}
                    topic={t('profiles.lights_roll_out')}
                    text={t('profiles.lights_roll_out_hint')}
                  />
                </span>
                <input
                  id="race-lights-roll-out"
                  type="number"
                  min="0"
                  step="0.1"
                  value={race.lightsRollOutS ?? ''}
                  oninput={(e) => (race.lightsRollOutS = numberOf(e.currentTarget))}
                />
              </div>
            {/if}
          {/if}
        </fieldset>
      {:else if raceTab === 'penalties'}
        <RacePenaltiesTab {t} bind:race {amountCell} />
      {:else}
        <RaceChangesTab {t} bind:race {amountCell} {notUsed} />
      {/if}
    </div>
  </Tabs>

  {#if raceTried && raceIssues.length > 0}
    <ul class="error" role="alert">
      {#each raceIssues as problem, index (index)}
        <li>{problemText(problem)}</li>
      {/each}
    </ul>
  {/if}
</EditorPanel>

<style>
  .tab-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding-top: 12px;
  }

  .not-used {
    color: var(--muted);
  }

  .amount-cell {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
</style>
