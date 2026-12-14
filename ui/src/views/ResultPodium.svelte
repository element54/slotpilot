<script lang="ts">
  // Up to three drivers on a podium (second, first, third), with their
  // photos and cars' images; all three steps always stand, without a driver
  // as an empty block with its number: on the winner screen and on the finish screen
  // of a heat.
  import Trophy from '@lucide/svelte/icons/trophy';
  import { formatLapTime } from '../lib/format';
  import type { Translate } from '../lib/i18n';
  import { laneNumber } from '../lib/lanes';
  import type { Lane, Podium, PodiumEntry } from '../lib/protocol';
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
    /** What stands over the first; `null`: nothing. */
    crown?: string | null;
    t: Translate;
  }

  let { podium, lanes, trackLanes, crown = null, t }: Props = $props();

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
          <div class="name">{entryName(entry, t)}</div>
          <div class="result mono">{entryResult(entry, podium, t)}</div>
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
    --medal: #c8824a;
    --medal-light: #e8ad7c;
  }

  .place.step-1 {
    flex-grow: 1.22;
    max-width: calc(440 * var(--v));
    --avatar: calc(150 * var(--v));
    --height: calc(280 * var(--v));
    --digit: calc(150 * var(--v));
    --name: calc(60 * var(--v));
    --medal: #e9b824;
    --medal-light: #ffdf6b;
  }

  .place.step-2 {
    --avatar: calc(110 * var(--v));
    --height: calc(210 * var(--v));
    --digit: calc(110 * var(--v));
    --medal: #b4bdc9;
    --medal-light: #e4e9ef;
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
    line-height: 1.1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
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
    /* Dark on every metal, whatever the theme. */
    color: #1c1505;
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
    color: #4c1d95;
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

    /* A third of a narrow screen: names take more lines, not cut. */
    .name {
      font-size: calc(0.7 * var(--name));
      white-space: normal;
      overflow-wrap: break-word;
      text-wrap: balance;
    }

    /* No room side by side. */
    .place .pictures {
      flex-direction: column;
    }
  }
</style>
