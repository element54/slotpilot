<script lang="ts">
  // Classic, formal certificate: a gold double frame with a guilloche band,
  // corner ornaments, a laurel round the place and a seal.

  import { digitScale, ordinal, placeAndDate } from '../lib/certificates';
  import { fit } from '../lib/fit';
  import { laurel } from './shapes';
  import type { DesignProps } from './props';

  let { certificate, texts, subtitle, logo, language, t }: DesignProps = $props();

  const place = $derived(ordinal(certificate.place, language, t));
  const wreath = laurel();
  const corners = [
    'translate(23 23)',
    'translate(187 23) scale(-1 1)',
    'translate(23 274) scale(1 -1)',
    'translate(187 274) scale(-1 -1)',
  ];
  const id = $props.id();
</script>

<div class="page">
  <svg class="frame" viewBox="0 0 210 297" aria-hidden="true">
    <defs>
      <pattern id="band-{id}" width="6" height="4" patternUnits="userSpaceOnUse">
        <path d="M0 2 Q1.5 0 3 2 T6 2" fill="none" stroke="#c9a961" stroke-width="0.25" />
        <path d="M0 2 Q1.5 4 3 2 T6 2" fill="none" stroke="#c9a961" stroke-width="0.25" />
      </pattern>
      <g id="corner-{id}">
        <path
          d="M0 0 C6 0 10 3 11 9 M0 0 C0 6 3 10 9 11"
          fill="none"
          stroke="#a8802f"
          stroke-width="0.45"
        />
        <path
          d="M2.5 2.5 C8 4 10 8 9 13 M2.5 2.5 C4 8 8 10 13 9"
          fill="none"
          stroke="#a8802f"
          stroke-width="0.3"
        />
        <circle cx="0" cy="0" r="1.6" fill="#a8802f" />
        <circle cx="11.5" cy="11.5" r="0.9" fill="#a8802f" />
        <path d="M5 5 L8 8" stroke="#a8802f" stroke-width="0.3" />
      </g>
    </defs>
    <rect x="12" y="12" width="186" height="273" fill="none" stroke="#a8802f" stroke-width="0.7" />
    <rect
      x="13.4"
      y="13.4"
      width="183.2"
      height="270.2"
      fill="none"
      stroke="#a8802f"
      stroke-width="0.25"
    />
    <path
      d="M14.6 14.6 H195.4 V282.4 H14.6 Z M18.6 18.6 V278.4 H191.4 V18.6 Z"
      fill="url(#band-{id})"
      fill-rule="evenodd"
    />
    <rect
      x="18.6"
      y="18.6"
      width="172.8"
      height="259.8"
      fill="none"
      stroke="#a8802f"
      stroke-width="0.25"
    />
    <rect x="20" y="20" width="170" height="257" fill="none" stroke="#a8802f" stroke-width="0.5" />
    {#each corners as transform (transform)}
      <use href="#corner-{id}" {transform} />
    {/each}
  </svg>

  {#if logo}<img class="track-logo" src={logo} alt="" />{/if}
  <div class="content">
    <div class="kicker" use:fit={{ key: texts.signature }}>
      SlotPilot{texts.signature ? ` · ${texts.signature}` : ''}
    </div>
    <h1 use:fit={{ key: language }}>{t('certificate.title')}</h1>
    <svg class="rule" viewBox="0 0 70 6" aria-hidden="true">
      <path d="M0 3 H29 M41 3 H70" stroke="#a8802f" stroke-width="0.35" />
      <path d="M35 0.5 L37.5 3 L35 5.5 L32.5 3 Z" fill="#a8802f" />
      <circle cx="30.5" cy="3" r="0.7" fill="#a8802f" />
      <circle cx="39.5" cy="3" r="0.7" fill="#a8802f" />
    </svg>
    <div class="event" use:fit={{ key: texts.event }}>{texts.event}</div>
    {#if subtitle}
      <div class="profile" use:fit={{ key: subtitle }}>{subtitle}</div>
    {/if}

    <div class="wreath">
      <svg viewBox="0 0 64 52" aria-hidden="true">
        {#each wreath.stems as points (points)}
          <polyline {points} fill="none" stroke="#a8802f" stroke-width="0.5" />
        {/each}
        {#each [...wreath.leaves, ...wreath.buds] as leaf, index (index)}
          <ellipse
            cx="0"
            cy={-leaf.ry}
            rx={leaf.rx}
            ry={leaf.ry}
            fill={leaf.light ? '#c4a052' : '#a8802f'}
            transform="translate({leaf.x} {leaf.y}) rotate({leaf.angle})"
          />
        {/each}
        <path d="M27.5 47.6 L32 45.6 L36.5 47.6 L35.3 51.6 L32 49.6 L28.7 51.6 Z" fill="#a8802f" />
      </svg>
      <div class="place" style:--digits={digitScale(place[0].length)}>
        <div class="digits">{place[0]}{place[1]}</div>
        <div class="lbl">{t('certificate.place')}</div>
      </div>
    </div>

    <div class="award">{t('certificate.awarded_to')}</div>
    <div class="driver" use:fit={{ key: certificate.name, min: 0.5 }}>{certificate.name}</div>
    {#if certificate.drivers.length > 0}
      <div class="crew">{certificate.drivers.join(' · ')}</div>
    {/if}
    {#if certificate.car}
      <div class="car">{certificate.car}</div>
    {/if}

    {#if certificate.stats.length > 0}
      <div class="results" style:--count={certificate.stats.length}>
        {#each certificate.stats as stat (stat.id)}
          <div>
            <div class="v">{stat.value}</div>
            <div class="k">{t(`certificate.stat.${stat.id}`)}</div>
          </div>
        {/each}
      </div>
    {/if}

    <div class="meta">{placeAndDate(texts, t)}</div>

    <div class="foot">
      <div class="sig"><div class="line">{texts.signature}</div></div>
      <svg class="seal" viewBox="0 0 26 26" aria-hidden="true">
        <circle cx="13" cy="13" r="12" fill="none" stroke="#a8802f" stroke-width="0.5" />
        <circle
          cx="13"
          cy="13"
          r="10.6"
          fill="none"
          stroke="#a8802f"
          stroke-width="0.25"
          stroke-dasharray="0.6 0.6"
        />
        <circle cx="13" cy="13" r="8" fill="none" stroke="#a8802f" stroke-width="0.25" />
        <path
          d="M13 7.2 L14.6 11.2 L18.8 11.4 L15.5 14 L16.7 18.2 L13 15.8 L9.3 18.2 L10.5 14 L7.2 11.4 L11.4 11.2 Z"
          fill="#a8802f"
        />
      </svg>
      <div class="sig"><div class="line">{t('certificate.date')}</div></div>
    </div>
  </div>
  <div class="logo"><img src="/logo-light.svg" alt="SlotPilot" /></div>
</div>

<style>
  .page {
    --ink: #1f2a3a;
    --gold: #a8802f;
    --gold-l: #d9c18a;
    --mute: #4b5566;
    position: relative;
    width: 210mm;
    height: 297mm;
    overflow: hidden;
    background: #fdfbf5;
    color: var(--ink);
    font-family:
      'Noto Serif Display', 'Palatino Linotype', Palatino, 'Book Antiqua', Georgia, serif;
  }

  .frame {
    position: absolute;
    inset: 0;
    width: 210mm;
    height: 297mm;
  }

  .content {
    position: absolute;
    left: 30mm;
    right: 30mm;
    top: 34mm;
    bottom: 38mm;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
  }

  .content > * {
    max-width: 100%;
  }

  /* Between the frame and the text, so it takes nothing from either. */
  .track-logo {
    position: absolute;
    left: 70mm;
    top: 22mm;
    width: 70mm;
    height: 11mm;
    object-fit: contain;
  }

  .kicker,
  h1,
  .event,
  .profile,
  .driver {
    width: 100%;
  }

  .kicker {
    letter-spacing: 0.55em;
    text-transform: uppercase;
    font-size: 9.5pt;
    color: var(--gold);
    text-indent: 0.55em;
  }

  h1 {
    /* The sheet's font, not the interface's heading font. */
    font-family: inherit;
    margin: 4mm 0 0;
    font-weight: 300;
    font-size: 64pt;
    letter-spacing: 0.08em;
    text-indent: 0.08em;
    line-height: 1;
    text-transform: uppercase;
  }

  .rule {
    width: 70mm;
    height: 6mm;
    margin: 3mm 0 4mm;
    flex: none;
  }

  .event {
    font-size: 17pt;
    font-style: italic;
  }

  .profile {
    font-size: 10.5pt;
    letter-spacing: 0.2em;
    text-transform: uppercase;
    margin-top: 1.5mm;
    color: var(--mute);
  }

  /* The wreath gives way when long names or a team take more room. */
  .wreath {
    position: relative;
    flex: 0 1 52mm;
    min-height: 40mm;
    aspect-ratio: 64 / 52;
    margin-top: 7mm;
  }

  .wreath svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }

  .place {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
  }

  .place .digits {
    font-weight: 600;
    font-size: calc(54pt * var(--digits));
    line-height: 0.9;
  }

  .place .lbl {
    font-size: 11pt;
    letter-spacing: 0.4em;
    text-indent: 0.4em;
    text-transform: uppercase;
    color: var(--gold);
    margin-top: 1mm;
  }

  .award {
    font-size: 11.5pt;
    font-style: italic;
    margin-top: 5mm;
    color: var(--mute);
  }

  .driver {
    font-family: 'Tangerine', 'URW Chancery L', 'Apple Chancery', 'Monotype Corsiva', cursive;
    font-weight: 700;
    font-size: 54pt;
    line-height: 1;
    margin-top: 1mm;
    overflow-wrap: anywhere;
  }

  .crew {
    font-size: 12pt;
    font-style: italic;
    margin-top: 0.5mm;
  }

  .car {
    font-size: 11pt;
    letter-spacing: 0.08em;
    color: var(--mute);
    margin-top: 1mm;
  }

  .results {
    display: grid;
    grid-template-columns: repeat(var(--count), 1fr);
    width: 100%;
    margin-top: 6mm;
    border-top: 0.3mm solid var(--gold-l);
    border-bottom: 0.3mm solid var(--gold-l);
    padding: 3mm 0;
  }

  .results > div {
    border-left: 0.2mm solid var(--gold-l);
  }

  .results > div:first-child {
    border-left: none;
  }

  .results .v {
    font-size: 17pt;
    font-weight: 700;
    font-variant-numeric: lining-nums tabular-nums;
  }

  .results .k {
    font-size: 8.5pt;
    letter-spacing: 0.22em;
    text-transform: uppercase;
    color: var(--gold);
    margin-top: 1mm;
  }

  .meta {
    margin-top: 5mm;
    font-size: 11.5pt;
  }

  .foot {
    margin-top: auto;
    width: 100%;
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
  }

  .sig {
    width: 52mm;
    text-align: center;
  }

  .sig .line {
    border-top: 0.3mm solid var(--ink);
    padding-top: 1.5mm;
    font-size: 10pt;
    letter-spacing: 0.25em;
    text-transform: uppercase;
    min-height: 1.2em;
  }

  .seal {
    width: 26mm;
    height: 26mm;
    flex: none;
  }

  .logo {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 23.5mm;
    text-align: center;
  }

  .logo img {
    height: 5.2mm;
    opacity: 0.9;
  }
</style>
