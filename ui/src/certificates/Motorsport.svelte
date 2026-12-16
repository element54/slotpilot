<script lang="ts">
  // Modern motorsport certificate: a checkered band fading in, speed
  // stripes, a huge italic place and slots for the driver's photo and the
  // car's image.

  import { digitScale, ordinal } from '../lib/certificates';
  import { fit } from '../lib/fit';
  import type { DesignProps } from './props';

  let { certificate, texts, subtitle, photo, carImage, logo, language, t }: DesignProps = $props();

  const place = $derived(ordinal(certificate.place, language, t));
  /** How wide each value's tile is, relative to the others. */
  const weight = {
    laps: 1,
    time: 1.4,
    best: 1.2,
    lane: 0.8,
    heats: 0.8,
    points: 1.2,
    wins: 0.8,
    rounds: 0.8,
    pole: 1.2,
    fastest: 1.2,
  };
  const columns = $derived(
    certificate.stats.map((stat) => `${weight[stat.id]}fr`).join(' ') || 'none',
  );
  const id = $props.id();
</script>

<div class="page">
  <div class="sheet">
    <svg class="deco" viewBox="0 0 186 273" aria-hidden="true">
      <defs>
        <pattern
          id="check-{id}"
          width="8"
          height="8"
          patternUnits="userSpaceOnUse"
          patternTransform="skewX(-14)"
        >
          <rect width="4" height="4" fill="#17202e" />
          <rect x="4" y="4" width="4" height="4" fill="#17202e" />
        </pattern>
        <linearGradient id="fade-{id}" x1="0" x2="1">
          <stop offset="0" stop-color="#fff" stop-opacity="1" />
          <stop offset="0.55" stop-color="#fff" stop-opacity="0" />
        </linearGradient>
      </defs>
      <rect x="0" y="0" width="186" height="16" fill="url(#check-{id})" />
      <rect x="0" y="0" width="186" height="16" fill="url(#fade-{id})" />
      <polygon points="120,16 186,16 186,22 114,22" fill="#f39c12" />
      <polygon points="138,24 186,24 186,27 136,27" fill="#3b82f6" />
      <polygon points="150,29 186,29 186,30.5 149,30.5" fill="#17202e" />
      <polygon points="0,255 70,255 66,259 0,259" fill="#f39c12" />
      <polygon points="0,261 46,261 44,263 0,263" fill="#3b82f6" />
      <polygon points="0,265 28,265 27,266.2 0,266.2" fill="#17202e" />
      <polygon points="92,80 112,80 82,152 62,152" fill="#f39c12" opacity="0.1" />
      <polygon points="116,80 124,80 94,152 86,152" fill="#3b82f6" opacity="0.1" />
    </svg>

    <div class="head">
      <div class="tag"><span>{t('certificate.result')}</span></div>
      <h1 use:fit={{ key: language }}>{t('certificate.title')}</h1>
      <div class="event" use:fit={{ key: `${texts.event}/${subtitle}` }}>
        {texts.event}{#if texts.event && subtitle}<b>/</b>{/if}{subtitle}
      </div>
    </div>

    <div class="podium" class:with-car={carImage !== null}>
      <div class="place" style:--digits={digitScale(place[0].length)}>
        <div class="digits">{place[0]}{place[1]}</div>
        <div class="lbl"><small>{t('certificate.placing')}</small>{t('certificate.place')}</div>
      </div>
      {#if photo}
        <div class="photo">
          <img src={photo} alt="" />
          <svg viewBox="0 0 50 62" preserveAspectRatio="none" aria-hidden="true">
            <polygon
              points="5.5,0.4 49.6,0.4 44.5,61.6 0.4,61.6"
              fill="none"
              stroke="#17202e"
              stroke-width="0.6"
            />
          </svg>
        </div>
      {/if}
      {#if carImage}
        <div class="photo car-image">
          <img src={carImage} alt="" />
          <svg viewBox="0 0 69 46" preserveAspectRatio="none" aria-hidden="true">
            <polygon
              points="4.4,0.4 68.6,0.4 64.6,45.6 0.4,45.6"
              fill="none"
              stroke="#17202e"
              stroke-width="0.6"
            />
          </svg>
        </div>
      {/if}
    </div>

    <div class="lower">
      <div class="driver">
        <div class="name" use:fit={{ key: certificate.name, min: 0.5 }}>{certificate.name}</div>
        {#if certificate.drivers.length > 0}
          <div class="crew">{certificate.drivers.join(' · ')}</div>
        {/if}
        {#if certificate.car}
          <div class="car">{certificate.car}</div>
        {/if}
      </div>

      {#if certificate.stats.length > 0}
        <div class="results" style:grid-template-columns={columns}>
          {#each certificate.stats as stat (stat.id)}
            <div class="tile" class:hl={stat.id === 'best' || stat.id === 'fastest'}>
              <div class="k">{t(`certificate.stat.${stat.id}`)}</div>
              <div class="v">{stat.value}</div>
            </div>
          {/each}
        </div>
      {/if}

      <div class="foot">
        <div class="where">
          <div class="k">{t('certificate.where_when')}</div>
          {[texts.location, texts.date].filter((text) => text !== '').join(' · ')}
        </div>
        <div class="sig">{texts.signature}</div>
      </div>
    </div>
    <div class="logo">
      {#if logo}<img class="track-logo" src={logo} alt="" />{/if}
      <img src="/logo-light.svg" alt="SlotPilot" />
    </div>
  </div>
</div>

<style>
  .page {
    --navy: #17202e;
    --orange: #f39c12;
    --grey: #5b6474;
    position: relative;
    width: 210mm;
    height: 297mm;
    overflow: hidden;
    background: #fff;
    color: var(--navy);
    font-family: 'Roboto', 'Helvetica Neue', Arial, sans-serif;
  }

  .sheet {
    position: absolute;
    inset: 12mm;
    overflow: hidden;
  }

  .deco {
    position: absolute;
    inset: 0;
    width: 186mm;
    height: 273mm;
  }

  .head {
    position: absolute;
    top: 28mm;
    left: 0;
    right: 0;
  }

  .tag,
  h1,
  .event,
  .lbl,
  .name,
  .tile .k,
  .where,
  .sig {
    font-family: 'Roboto Condensed', 'Arial Narrow', 'Helvetica Neue', Arial, sans-serif;
  }

  .tag {
    display: inline-block;
    font-weight: 700;
    font-style: italic;
    font-size: 10pt;
    letter-spacing: 0.25em;
    text-transform: uppercase;
    color: #fff;
    background: var(--navy);
    padding: 1.2mm 4mm 1.2mm 3mm;
    transform: skewX(-14deg);
    margin-left: 1.5mm;
  }

  .tag span {
    display: inline-block;
    transform: skewX(14deg);
  }

  h1 {
    margin: 3mm 0 0;
    font-weight: 700;
    font-style: italic;
    font-size: 76pt;
    line-height: 0.95;
    letter-spacing: -0.01em;
    text-transform: uppercase;
    width: 100%;
  }

  .event {
    font-size: 15pt;
    font-weight: 500;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    margin-top: 2mm;
    width: 100%;
  }

  .event b {
    color: var(--orange);
    font-weight: 700;
    padding: 0 1.5mm;
  }

  .podium {
    position: absolute;
    top: 83mm;
    left: 0;
    right: 0;
    height: 62mm;
    display: flex;
    align-items: stretch;
    gap: 8mm;
  }

  .place {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: flex-end;
  }

  .place .digits {
    font-weight: 900;
    font-style: italic;
    font-size: calc(190pt * var(--digits));
    line-height: 0.74;
    color: var(--orange);
    letter-spacing: -0.04em;
    white-space: nowrap;
  }

  .place .lbl {
    font-weight: 700;
    font-style: italic;
    font-size: 30pt;
    text-transform: uppercase;
    margin-left: 5mm;
    margin-bottom: 1mm;
    line-height: 1;
  }

  .place .lbl small {
    display: block;
    font-size: 10pt;
    letter-spacing: 0.2em;
    color: var(--grey);
    font-weight: 500;
    margin-bottom: 1.5mm;
  }

  .photo {
    width: 50mm;
    flex: none;
    position: relative;
  }

  .photo img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    clip-path: polygon(11% 0, 100% 0, 89% 100%, 0 100%);
  }

  .photo svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }

  /* With the car beside the driver the pictures are lower, and the place
     gives up some of its size, its word standing above it. */
  .with-car {
    align-items: flex-end;
    gap: 2mm;
  }

  .with-car .place {
    flex-direction: column-reverse;
    align-items: flex-start;
    justify-content: flex-start;
    gap: 8mm;
  }

  .with-car .place .digits {
    font-size: calc(130pt * var(--digits));
  }

  .with-car .place .lbl {
    font-size: 24pt;
    margin: 0;
  }

  .with-car .photo {
    width: 37mm;
    height: 46mm;
  }

  .with-car .car-image {
    width: 69mm;
  }

  .with-car .car-image img {
    clip-path: polygon(6.4% 0, 100% 0, 93.6% 100%, 0 100%);
  }

  .lower {
    position: absolute;
    top: 160mm;
    left: 0;
    right: 0;
    bottom: 31mm;
    display: flex;
    flex-direction: column;
    gap: 9mm;
  }

  .driver {
    border-left: 2.2mm solid var(--orange);
    padding-left: 5mm;
  }

  .driver .name {
    font-weight: 700;
    font-style: italic;
    font-size: 40pt;
    line-height: 1;
    text-transform: uppercase;
    overflow-wrap: anywhere;
  }

  .driver .crew {
    font-size: 12.5pt;
    font-weight: 500;
    margin-top: 2mm;
  }

  .driver .car {
    font-size: 11.5pt;
    color: var(--grey);
    margin-top: 2mm;
    letter-spacing: 0.04em;
  }

  .results {
    display: grid;
    gap: 3mm;
    margin: 0 2mm;
  }

  .tile {
    position: relative;
    padding: 3.5mm 4mm 3mm 6mm;
    min-width: 0;
  }

  .tile::before {
    content: '';
    position: absolute;
    inset: 0;
    border: 0.45mm solid var(--navy);
    transform: skewX(-12deg);
  }

  .tile.hl::before {
    background: #fff4e0;
    border-color: var(--orange);
  }

  .tile .k {
    position: relative;
    font-size: 8.5pt;
    text-transform: uppercase;
    letter-spacing: 0.18em;
    color: var(--grey);
    white-space: nowrap;
  }

  .tile .v {
    position: relative;
    font-family: 'JetBrains Mono', 'Roboto Mono', monospace;
    font-weight: 500;
    font-size: 17pt;
    margin-top: 1mm;
    white-space: nowrap;
  }

  .foot {
    margin-top: auto;
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 10mm;
  }

  .where {
    font-size: 12pt;
    line-height: 1.45;
  }

  .where .k {
    font-size: 8.5pt;
    letter-spacing: 0.18em;
    color: var(--grey);
    text-transform: uppercase;
  }

  .sig {
    width: 65mm;
    flex: none;
    border-top: 0.35mm solid var(--navy);
    padding-top: 1.5mm;
    font-size: 9pt;
    letter-spacing: 0.2em;
    text-transform: uppercase;
    color: var(--grey);
    min-height: 1.2em;
  }

  .logo {
    position: absolute;
    right: 0;
    bottom: 10mm;
    height: 14mm;
    display: flex;
    align-items: center;
    gap: 7mm;
  }

  .logo img {
    height: 6mm;
    display: block;
  }

  .logo .track-logo {
    max-width: 50mm;
    height: 100%;
    object-fit: contain;
  }
</style>
