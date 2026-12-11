<script lang="ts">
  // A race poster of the 60s and 70s: cream paper, three stripes bending
  // like a track corner, a sunburst and a medal with the place.

  import type { CertificateTexts } from '../lib/api';
  import { digitScale, ordinal, type Certificate } from '../lib/certificates';
  import { fit } from '../lib/fit';
  import type { Language, MessageKey, Params } from '../lib/i18n';
  import { sunburst } from './shapes';

  interface Props {
    certificate: Certificate;
    texts: CertificateTexts;
    subtitle: string;
    /** Unused: the design has no place for a photo. */
    photo?: string | null;
    language: Language;
    t: (key: MessageKey, params?: Params) => string;
  }

  let { certificate, texts, subtitle, language, t }: Props = $props();

  const place = $derived(ordinal(certificate.place, language, t));
  const rays = sunburst(85, 142, 80);
  const id = $props.id();
</script>

<div class="page">
  <svg class="bg" viewBox="0 0 210 297" aria-hidden="true">
    <defs>
      <clipPath id="panel-{id}"><rect x="12" y="12" width="186" height="273" rx="8" /></clipPath>
      <clipPath id="sun-{id}"><circle cx="85" cy="142" r="50" /></clipPath>
    </defs>
    <rect x="12" y="12" width="186" height="273" rx="8" fill="#f6ecd6" />
    <g clip-path="url(#panel-{id})">
      <g clip-path="url(#sun-{id})">
        {#each rays as points (points)}
          <polygon {points} fill="#efd49a" />
        {/each}
      </g>
      <circle
        cx="85"
        cy="142"
        r="50"
        fill="none"
        stroke="#e3ac3f"
        stroke-width="0.4"
        opacity="0.6"
      />
      <g fill="none" stroke-width="5">
        <path d="M12 96 H150 A24 24 0 0 1 174 120 V285" stroke="#e3ac3f" />
        <path d="M12 89.5 H150 A30.5 30.5 0 0 1 180.5 120 V285" stroke="#d9662a" />
        <path d="M12 83 H150 A37 37 0 0 1 187 120 V285" stroke="#5a2e16" />
      </g>
      <circle cx="85" cy="142" r="35" fill="#d9662a" />
      <circle cx="85" cy="142" r="31.5" fill="none" stroke="#f6ecd6" stroke-width="0.6" />
      <circle
        cx="85"
        cy="142"
        r="30"
        fill="none"
        stroke="#f6ecd6"
        stroke-width="0.25"
        stroke-dasharray="0.8 0.8"
      />
      <g fill="#f6ecd6">
        {#each [-9, 0, 9] as dx (dx)}
          <path
            d="M0 -2 L0.6 -0.6 L2 -0.6 L0.9 0.3 L1.3 1.8 L0 0.9 L-1.3 1.8 L-0.9 0.3 L-2 -0.6 L-0.6 -0.6 Z"
            transform="translate({85 + dx} {dx === 0 ? 115 : 116.5})"
          />
        {/each}
      </g>
    </g>
    <rect
      x="12"
      y="12"
      width="186"
      height="273"
      rx="8"
      fill="none"
      stroke="#5a2e16"
      stroke-width="1.2"
    />
    <rect
      x="15"
      y="15"
      width="180"
      height="267"
      rx="6"
      fill="none"
      stroke="#5a2e16"
      stroke-width="0.3"
    />
  </svg>

  <div class="pre">{t('certificate.slot_car_race')}</div>
  <h1 use:fit={{ key: language }}>{t('certificate.title')}</h1>
  <div class="event" use:fit={{ key: `${texts.event}/${subtitle}`, min: 0.6 }}>
    <b>{texts.event}</b>{#if texts.event && subtitle}{' — '}{/if}{subtitle}
  </div>

  <div class="medal" style:--digits={digitScale(place[0].length)}>
    <div class="digits">{place[0]}{place[1]}</div>
    <div class="lbl">{t('certificate.place')}</div>
  </div>

  <div class="lower">
    <div class="driverwrap">
      <div class="award">{t('certificate.driven_by')}</div>
      <div class="driver" use:fit={{ key: certificate.name, min: 0.5 }}>{certificate.name}</div>
      {#if certificate.drivers.length > 0}
        <div class="car">{certificate.drivers.join(' · ')}</div>
      {/if}
      {#if certificate.car}<div class="car">{certificate.car}</div>{/if}
    </div>

    {#if certificate.stats.length > 0}
      <div class="results" style:--count={certificate.stats.length}>
        {#each certificate.stats as stat (stat.id)}
          <div class="pill">
            <div class="v">{stat.value}</div>
            <div class="k">{t(`certificate.stat.${stat.id}`)}</div>
          </div>
        {/each}
      </div>
    {/if}

    <div class="foot">
      <div class="where">
        {#if texts.location}<i>{texts.location}</i><br />{/if}{texts.date}
      </div>
      <div class="sig">{texts.signature}</div>
    </div>
  </div>
  <div class="logo"><img src="/logo-light.svg" alt="SlotPilot" /></div>
</div>

<style>
  .page {
    --brown: #5a2e16;
    --orange: #d9662a;
    --mustard: #e3ac3f;
    --cream: #f6ecd6;
    --ink: #3a1f10;
    position: relative;
    width: 210mm;
    height: 297mm;
    overflow: hidden;
    background: #fff;
    color: var(--ink);
    font-family: 'Fraunces', 'Bookman Old Style', 'URW Bookman', Georgia, serif;
  }

  .bg {
    position: absolute;
    inset: 0;
    width: 210mm;
    height: 297mm;
  }

  .pre,
  h1,
  .event,
  .medal,
  .lower,
  .logo {
    position: absolute;
  }

  .pre,
  h1,
  .medal .lbl,
  .award,
  .pill,
  .sig {
    font-family: 'Jost', 'Century Gothic', 'URW Gothic', 'Avenir', sans-serif;
  }

  .pre {
    left: 24mm;
    top: 24mm;
    font-weight: 600;
    font-size: 9.5pt;
    letter-spacing: 0.45em;
    color: var(--orange);
    text-transform: uppercase;
  }

  h1 {
    left: 22mm;
    right: 22mm;
    top: 31mm;
    margin: 0;
    font-weight: 600;
    font-size: 80pt;
    line-height: 1;
    letter-spacing: -0.02em;
    text-transform: uppercase;
    color: var(--brown);
    text-shadow: 1.2mm 1.2mm 0 var(--mustard);
  }

  .event {
    left: 24mm;
    right: 22mm;
    top: 63mm;
    font-style: italic;
    font-weight: 300;
    font-size: 17pt;
  }

  .event b {
    font-style: normal;
    font-weight: 700;
  }

  .medal {
    left: 50mm;
    top: 107mm;
    width: 70mm;
    height: 70mm;
    border-radius: 50%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    color: var(--cream);
  }

  .medal .digits {
    font-weight: 700;
    font-size: calc(92pt * var(--digits));
    line-height: 0.85;
    margin-top: 4mm;
    white-space: nowrap;
  }

  .medal .lbl {
    font-weight: 600;
    font-size: 14pt;
    letter-spacing: 0.45em;
    text-indent: 0.45em;
    text-transform: uppercase;
    margin-top: 1mm;
  }

  .lower {
    left: 22mm;
    width: 138mm;
    top: 192mm;
    bottom: 23mm;
    display: flex;
    flex-direction: column;
    gap: 7mm;
  }

  .driverwrap {
    text-align: center;
  }

  .award {
    font-size: 10pt;
    letter-spacing: 0.3em;
    text-transform: uppercase;
    color: var(--orange);
    font-weight: 600;
  }

  .driver {
    font-weight: 700;
    font-size: 38pt;
    line-height: 1.1;
    color: var(--brown);
    margin-top: 1mm;
    overflow-wrap: anywhere;
  }

  .car {
    font-style: italic;
    font-weight: 300;
    font-size: 12pt;
    margin-top: 1mm;
  }

  .results {
    display: grid;
    grid-template-columns: repeat(var(--count), minmax(0, 1fr));
    gap: 2.5mm;
  }

  .pill {
    border: 0.6mm solid var(--brown);
    border-radius: 6mm;
    text-align: center;
    padding: 2mm 4mm 2.2mm;
    background: #fbf5e8;
    min-width: 22mm;
  }

  .pill .v {
    font-weight: 600;
    font-size: 15pt;
    line-height: 1.1;
    color: var(--brown);
    white-space: nowrap;
  }

  .pill .k {
    font-size: 7pt;
    letter-spacing: 0.2em;
    text-transform: uppercase;
    color: var(--orange);
    font-weight: 600;
    margin-top: 0.6mm;
    white-space: nowrap;
  }

  .foot {
    margin-top: auto;
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 8mm;
  }

  .where {
    font-size: 11pt;
    line-height: 1.35;
  }

  .where i {
    font-weight: 300;
  }

  .sig {
    width: 58mm;
    flex: none;
    border-top: 0.45mm solid var(--brown);
    padding-top: 1.2mm;
    text-align: center;
    font-size: 8.5pt;
    letter-spacing: 0.3em;
    text-transform: uppercase;
    font-weight: 600;
    min-height: 1.2em;
  }

  .logo {
    right: 18mm;
    top: 18.5mm;
  }

  .logo img {
    height: 5mm;
    display: block;
  }
</style>
