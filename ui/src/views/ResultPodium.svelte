<script lang="ts">
  // Up to three drivers on a podium (second, first, third), with their
  // photos and cars' images; all three steps always stand, without a driver
  // as an empty block with its number: on the winner screen and on the finish screen
  // of a heat.
  import Trophy from '@lucide/svelte/icons/trophy';
  import DriverName from './DriverName.svelte';
  import { formatLapTime } from '../lib/format';
  import type { Translate } from '../lib/i18n';
  import { laneNumber } from '../lib/lanes';
  import type { DriverRef, Lane, Podium } from '../lib/protocol';
  import { entryViewName } from '../lib/views/names';
  import {
    entryColor,
    entryName,
    entryResult,
    fastestEntry,
    gapText,
    initials,
    isOwnEntry,
    podiumSteps,
  } from '../lib/views/podium';

  interface Props {
    podium: Podium;
    /** The lanes the display chose; `null`: all. Their drivers stand out. */
    lanes: number[] | null;
    trackLanes: Lane[];
    /** All drivers of the run. */
    drivers: readonly DriverRef[];
    /** With how many digits metre laps are written (`runMetreLapDigits`). */
    metreDigits: number;
    /** What stands over the first; `null`: nothing. */
    crown?: string | null;
    t: Translate;
  }

  let { podium, lanes, trackLanes, drivers, metreDigits, crown = null, t }: Props = $props();

  const qualifying = $derived(podium.ranking === 'qualifying');
  const fastest = $derived(qualifying ? null : fastestEntry(podium));
</script>

<div class="podium">
  {#each podiumSteps(podium) as { entry, step } (step)}
    {#if entry === null}
      <!-- Nobody stands here: only the step, which screen readers skip. -->
      <div class="place step-{step} empty" aria-hidden="true">
        <div class="block"><div class="digit mono">{step}</div></div>
      </div>
    {:else}
      <div
        class="place step-{step}"
        class:own={isOwnEntry(entry, lanes, trackLanes)}
        style:--lane-color={entryColor(entry, trackLanes)}
      >
        {#if step === 1 && crown !== null}
          <div class="crown"><Trophy aria-hidden="true" />{crown}</div>
        {/if}
        <div class="pictures">
          {#if entry.driver?.photo}
            <img class="avatar" src={entry.driver.photo} alt="" />
          {:else if !entry.car?.photo}
            <div class="avatar initials" aria-hidden="true">{initials(entryName(entry, t))}</div>
          {/if}
          {#if entry.car?.photo}
            <img class="car-image" src={entry.car.photo} alt="" />
          {/if}
        </div>
        <div class="who">
          {#if entry.lane !== null}
            <div class="label">{laneNumber(t, entry.lane + 1)}</div>
          {/if}
          <div class="name">
            <DriverName name={entryViewName(entry, drivers, t)} least={0.35} />
          </div>
          <div class="result mono">{entryResult(entry, podium, metreDigits, t)}</div>
        </div>
        <div class="block">
          <div class="digit mono">{entry.position}</div>
          {#if qualifying}
            {#if step !== 1}
              <div class="best"><span class="mono">{gapText(entry, podium, t)}</span></div>
            {/if}
          {:else}
            <div class="best">
              {t('view.best_lap')}
              <span class="mono" class:fastest={fastest === entry}>
                {formatLapTime(entry.best_lap_ms)}
              </span>
            </div>
          {/if}
        </div>
      </div>
    {/if}
  {/each}
</div>

<style>
  /* The steps are gold, silver and bronze by place; the lane's colour is in
     the stripe on top of them, round the pictures and behind its number. */
  .podium {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    gap: calc(24 * var(--v));
    --whole: var(--v);
  }

  /* With less height than the winner's step needs (690 of the draft's
     pixels), e.g. above the table of a series, all of it shrinks. */
  @media (orientation: landscape) {
    .podium {
      container-type: size;
    }

    .place {
      --v: min(var(--whole), 100cqh / 690);
    }
  }

  .place {
    flex: 1 1 0;
    max-width: calc(360 * var(--v));
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: calc(14 * var(--v));
    --avatar: calc(100 * var(--v));
    --height: calc(160 * var(--v));
    --digit: calc(90 * var(--v));
    --name: calc(44 * var(--v));
    --medal: var(--medal-bronze);
    --medal-light: var(--medal-bronze-light);
  }

  .place.step-1 {
    flex-grow: 1.22;
    max-width: calc(440 * var(--v));
    --avatar: calc(150 * var(--v));
    --height: calc(280 * var(--v));
    --digit: calc(150 * var(--v));
    --name: calc(60 * var(--v));
    --medal: var(--medal-gold);
    --medal-light: var(--medal-gold-light);
  }

  .place.step-2 {
    --avatar: calc(110 * var(--v));
    --height: calc(210 * var(--v));
    --digit: calc(110 * var(--v));
    --medal: var(--medal-silver);
    --medal-light: var(--medal-silver-light);
  }

  .avatar {
    width: var(--avatar);
    height: var(--avatar);
    box-sizing: border-box;
    border-radius: 50%;
    border: calc(6 * var(--v)) solid var(--lane-color);
    object-fit: cover;
    background: var(--surface);
  }

  .pictures {
    max-width: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: calc(16 * var(--v));
  }

  .pictures .avatar {
    flex: none;
  }

  .place .car-image {
    height: calc(0.8 * var(--avatar));
    --car-image-edge: calc(4 * var(--v));
  }

  .initials {
    display: grid;
    place-items: center;
    font-weight: 800;
    font-size: calc(var(--avatar) * 0.4);
  }

  .who {
    max-width: 100%;
    text-align: center;
  }

  .who .label {
    display: inline-block;
    margin-bottom: calc(4 * var(--v));
    padding: calc(2 * var(--v)) calc(12 * var(--v));
    border-radius: calc(8 * var(--v));
    background: var(--lane-color);
    color: var(--on-lane);
    font-weight: 800;
  }

  .name {
    font-size: var(--name);
    font-weight: 800;
  }

  .result {
    margin-top: calc(6 * var(--v));
    font-size: calc(22 * var(--v));
  }

  .block {
    width: 100%;
    height: var(--height);
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: calc(8 * var(--v));
    padding-top: calc(18 * var(--v));
    /* Dark on every metal, in both colour schemes. */
    color: var(--medal-ink);
    background: linear-gradient(170deg, var(--medal-light), var(--medal) 70%);
    border-radius: calc(20 * var(--v)) calc(20 * var(--v)) 0 0;
    border-top: calc(10 * var(--v)) solid var(--lane-color);
  }

  .digit {
    font-size: var(--digit);
    font-weight: 800;
    line-height: 1;
  }

  .best {
    font-size: calc(15 * var(--v));
    text-transform: uppercase;
  }

  .best .mono {
    font-size: calc(20 * var(--v));
    font-weight: 700;
    text-transform: none;
  }

  .best .mono.fastest {
    color: var(--medal-fastest);
  }

  /* A step without a driver: no lane's colour and only a hint of the metal. */
  .empty {
    --lane-color: color-mix(in srgb, var(--medal) 60%, var(--surface));
  }

  .empty .block {
    color: var(--muted);
    background: color-mix(in srgb, var(--medal) 28%, var(--surface));
  }

  .own .block {
    outline: calc(5 * var(--v)) solid var(--accent);
  }

  /* Taller than wide (a phone). */
  @media (orientation: portrait) {
    .podium {
      flex: none;
      padding-top: calc(48 * var(--v));
    }

    /* A third of a narrow screen. */
    .name {
      font-size: calc(0.7 * var(--name));
    }

    /* No room side by side. */
    .place .pictures {
      flex-direction: column;
    }
  }
</style>
