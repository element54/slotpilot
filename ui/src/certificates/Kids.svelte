<script lang="ts">
  // Colourful certificate for children: confetti, a star with the place,
  // a little car on a track and bubbles for the values.

  import { digitScale, ordinal } from '../lib/certificates';
  import { fit } from '../lib/fit';
  import { confetti } from './shapes';
  import type { DesignProps } from './props';

  let { certificate, texts, subtitle, logo, language, t }: DesignProps = $props();

  const place = $derived(ordinal(certificate.place, language, t));
  const colours = ['#ef4b4b', '#f7931e', '#ffcf33', '#33b679', '#3a8ee6', '#8e5bd6'];
  const titleColours = [...colours, '#ef4b4b'];
  const tilt = [-6, 4, -3, 5, -4, 3, -5];
  const letters = $derived([...t('certificate.title')]);
  const pieces = confetti(
    [
      [18, 18, 52, 60],
      [158, 18, 192, 60],
      [18, 62, 66, 140],
      [144, 62, 192, 140],
      [18, 244, 40, 252],
      [170, 244, 192, 252],
    ],
    colours,
  );
  const star =
    '105.00,64.00 117.34,83.01 139.24,88.88 124.97,106.49 126.16,129.12 105.00,121.00 83.84,129.12 85.03,106.49 70.76,88.88 92.66,83.01';
  /** Each value's bubble: its colours and icon. */
  const bubble = {
    laps: 'b1',
    time: 'b2',
    best: 'b3',
    lane: 'b4',
    heats: 'b1',
    points: 'b2',
    wins: 'b3',
    rounds: 'b1',
    pole: 'b2',
    fastest: 'b3',
  } as const;
</script>

<div class="page">
  <svg class="bg" viewBox="0 0 210 297" aria-hidden="true">
    <rect
      x="12"
      y="12"
      width="186"
      height="273"
      rx="10"
      fill="none"
      stroke="#ffcf33"
      stroke-width="1.6"
    />
    <rect
      x="14.6"
      y="14.6"
      width="180.8"
      height="267.8"
      rx="8"
      fill="none"
      stroke="#3a8ee6"
      stroke-width="0.5"
      stroke-dasharray="2.5 2"
    />

    {#each pieces as piece, index (index)}
      {@const at = `translate(${piece.x.toFixed(1)} ${piece.y.toFixed(1)}) rotate(${piece.angle.toFixed(0)})`}
      {#if piece.shape === 'dot'}
        <circle
          cx={piece.x.toFixed(1)}
          cy={piece.y.toFixed(1)}
          r={piece.size}
          fill={piece.colour}
        />
      {:else if piece.shape === 'strip'}
        <rect
          x="-1.6"
          y="-0.7"
          width="3.2"
          height="1.4"
          rx="0.4"
          fill={piece.colour}
          transform={at}
        />
      {:else if piece.shape === 'squiggle'}
        <path
          d="M-2 0 q1 -1.6 2 0 t2 0"
          fill="none"
          stroke={piece.colour}
          stroke-width="0.7"
          stroke-linecap="round"
          transform={at}
        />
      {:else}
        <polygon points="0,-1.6 1.4,1 -1.4,1" fill={piece.colour} transform={at} />
      {/if}
    {/each}

    <g transform="translate(0 2)">
      <polygon
        points={star}
        fill="#ffcf33"
        stroke="#f7931e"
        stroke-width="3"
        stroke-linejoin="round"
      />
      <polygon
        points={star}
        fill="none"
        stroke="#fff"
        stroke-width="0.6"
        stroke-linejoin="round"
        transform="translate(105 97) scale(0.86) translate(-105 -97)"
      />
      <path d="M78 123 H132 L128 129 L132 135 H78 L82 129 Z" fill="#ef4b4b" />
    </g>

    <g transform="translate(0 142)">
      <rect x="22" y="14" width="166" height="9" rx="4.5" fill="#55607d" />
      <line
        x1="27"
        y1="18.5"
        x2="183"
        y2="18.5"
        stroke="#fff"
        stroke-width="0.7"
        stroke-dasharray="4 3"
      />
      <g stroke="#3a8ee6" stroke-width="1.2" stroke-linecap="round">
        <line x1="52" y1="3" x2="68" y2="3" />
        <line x1="46" y1="7.5" x2="66" y2="7.5" />
        <line x1="56" y1="12" x2="68" y2="12" />
      </g>
      <g transform="translate(74 -6)">
        <path
          d="M2 17 C2 12 6 10.5 12 10 L22 9 C25 4.5 30 2.5 37 2.5 C44 2.5 48 5 51 9 L58 10 C62 10.5 64 13 64 17 Z"
          fill="#ef4b4b"
          stroke="#22305a"
          stroke-width="0.8"
          stroke-linejoin="round"
        />
        <path
          d="M25 9.2 C27.5 5.8 31 4.4 36.5 4.4 C41.5 4.4 44.5 6 46.8 9.2 Z"
          fill="#bfe1ff"
          stroke="#22305a"
          stroke-width="0.6"
        />
        <line x1="36" y1="4.5" x2="36" y2="9.2" stroke="#22305a" stroke-width="0.6" />
        <circle cx="31" cy="13.5" r="3.2" fill="#fff" stroke="#22305a" stroke-width="0.5" />
        <text
          x="31"
          y="15.2"
          text-anchor="middle"
          font-family="Jost, sans-serif"
          font-weight="600"
          font-size={place[0].length > 1 ? 3.2 : 4.6}
          fill="#22305a"
        >
          {place[0]}
        </text>
        <rect x="2" y="13" width="4" height="2" rx="1" fill="#ffcf33" />
        <circle cx="14" cy="17.5" r="5" fill="#22305a" />
        <circle cx="14" cy="17.5" r="2.2" fill="#cfd6e6" />
        <circle cx="52" cy="17.5" r="5" fill="#22305a" />
        <circle cx="52" cy="17.5" r="2.2" fill="#cfd6e6" />
      </g>
      <g transform="translate(168 -14)">
        <line x1="0" y1="0" x2="0" y2="30" stroke="#22305a" stroke-width="1" />
        <g transform="translate(0.5 0)">
          <rect width="12" height="8" fill="#fff" stroke="#22305a" stroke-width="0.4" />
          {#each [[0, 0], [6, 0], [3, 2.67], [9, 2.67], [0, 5.33], [6, 5.33]] as [x, y] (`${x}/${y}`)}
            <rect {x} {y} width="3" height="2.67" fill="#22305a" />
          {/each}
        </g>
      </g>
    </g>
  </svg>

  <h1 use:fit={{ key: language }}>
    {#each letters as letter, index (index)}
      <span
        style:color={titleColours[index % titleColours.length]}
        style:transform="rotate({tilt[index % tilt.length]}deg) translateY({index % 2 ? -1 : 1}mm)"
      >
        {letter}
      </span>
    {/each}
  </h1>
  <div class="event">
    <span use:fit={{ key: `${texts.event}/${subtitle}`, min: 0.6 }}>
      {texts.event}{#if texts.event && subtitle}{' · '}{/if}<i>{subtitle}</i>
    </span>
  </div>
  <div class="place" style:--digits={digitScale(place[0].length)}>
    <div class="digits">{place[0]}{place[1]}</div>
  </div>
  <div class="ribbon">{t('certificate.place')}</div>
  {#if logo}<div class="track-logo"><img src={logo} alt="" /></div>{/if}

  <div class="lower">
    <div class="hello">{t('certificate.cheer')}</div>
    <div class="namebox">
      <div class="name" use:fit={{ key: certificate.name, min: 0.5 }}>{certificate.name}</div>
      {#if certificate.drivers.length > 0}
        <div class="car">{certificate.drivers.join(' · ')}</div>
      {/if}
      {#if certificate.car}<div class="car">{certificate.car}</div>{/if}
    </div>

    {#if certificate.stats.length > 0}
      <div class="results" style:--count={certificate.stats.length}>
        {#each certificate.stats as stat (stat.id)}
          <div class="bub {bubble[stat.id]}">
            <svg viewBox="0 0 10 10" aria-hidden="true">
              {#if stat.id === 'laps' || stat.id === 'heats'}
                <line x1="2" y1="1" x2="2" y2="9.5" stroke="#22305a" stroke-width="0.7" />
                <rect
                  x="2.3"
                  y="1"
                  width="6"
                  height="4"
                  fill="#fff"
                  stroke="#22305a"
                  stroke-width="0.4"
                />
                <rect x="2.3" y="1" width="2" height="2" fill="#22305a" />
                <rect x="6.3" y="1" width="2" height="2" fill="#22305a" />
                <rect x="4.3" y="3" width="2" height="2" fill="#22305a" />
              {:else if stat.id === 'time'}
                <circle cx="5" cy="5.6" r="3.8" fill="#fff" stroke="#22305a" stroke-width="0.6" />
                <rect x="4.2" y="0.4" width="1.6" height="1" fill="#22305a" />
                <line
                  x1="5"
                  y1="5.6"
                  x2="5"
                  y2="3"
                  stroke="#3a8ee6"
                  stroke-width="0.6"
                  stroke-linecap="round"
                />
                <line
                  x1="5"
                  y1="5.6"
                  x2="6.6"
                  y2="6.4"
                  stroke="#22305a"
                  stroke-width="0.5"
                  stroke-linecap="round"
                />
              {:else if stat.id === 'best' || stat.id === 'fastest'}
                <path
                  d="M6 0.5 L2 5.6 H4.8 L3.8 9.5 L8 4.2 H5.2 Z"
                  fill="#ffcf33"
                  stroke="#22305a"
                  stroke-width="0.45"
                  stroke-linejoin="round"
                />
              {:else}
                <rect x="1" y="1" width="8" height="8" rx="1.6" fill="#55607d" />
                <line
                  x1="5"
                  y1="1.6"
                  x2="5"
                  y2="8.4"
                  stroke="#fff"
                  stroke-width="0.5"
                  stroke-dasharray="1.2 0.8"
                />
                <circle cx="7" cy="5" r="1.2" fill="#ffcf33" />
              {/if}
            </svg>
            <div class="v">{stat.value}</div>
            <div class="k">{t(`certificate.stat.${stat.id}`)}</div>
          </div>
        {/each}
      </div>
    {/if}

    <div class="foot">
      <div class="where">
        {#if texts.location}<b>{texts.location}</b><br />{/if}{texts.date}
      </div>
      <div class="sig">{texts.signature}</div>
    </div>
  </div>
  <div class="logo"><img src="/logo-light.svg" alt="SlotPilot" /></div>
</div>

<style>
  .page {
    --navy: #22305a;
    --red: #ef4b4b;
    --orange: #f7931e;
    --blue: #3a8ee6;
    --purple: #8e5bd6;
    --green: #33b679;
    position: relative;
    width: 210mm;
    height: 297mm;
    overflow: hidden;
    background: #fff;
    color: var(--navy);
    font-family: 'Jost', 'Century Gothic', 'URW Gothic', 'Avenir', sans-serif;
  }

  .bg {
    position: absolute;
    inset: 0;
    width: 210mm;
    height: 297mm;
  }

  h1,
  .event,
  .place,
  .ribbon,
  .lower,
  .logo {
    position: absolute;
  }

  h1 {
    /* The sheet's font, not the interface's heading font. */
    font-family: inherit;
    left: 20mm;
    right: 20mm;
    top: 21mm;
    margin: 0;
    text-align: center;
    font-weight: 600;
    font-size: 64pt;
    line-height: 1;
    letter-spacing: 0.02em;
  }

  h1 span {
    display: inline-block;
    text-shadow: 0.7mm 0.7mm 0 var(--navy);
  }

  .event {
    left: 24mm;
    right: 24mm;
    top: 50mm;
    text-align: center;
  }

  .event span {
    display: inline-block;
    max-width: 100%;
    box-sizing: border-box;
    background: #eef5ff;
    border: 0.5mm solid var(--blue);
    border-radius: 10mm;
    padding: 1.6mm 6mm;
    font-size: 12.5pt;
    font-weight: 600;
  }

  .event span i {
    font-style: normal;
    font-weight: 400;
    color: #4a5680;
  }

  .place {
    left: 69mm;
    width: 72mm;
    top: 70mm;
    height: 60mm;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
  }

  .place .digits {
    font-weight: 600;
    font-size: calc(64pt * var(--digits));
    line-height: 1;
    margin-top: 4mm;
    margin-left: 2mm;
    white-space: nowrap;
  }

  /* A sticker over the confetti beside the star. */
  .track-logo {
    position: absolute;
    left: 148mm;
    width: 40mm;
    top: 72mm;
    height: 24mm;
    box-sizing: border-box;
    padding: 2.5mm;
    border: 0.6mm solid var(--blue);
    border-radius: 4mm;
    background: #fff;
    transform: rotate(5deg);
  }

  .track-logo img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  .ribbon {
    left: 82mm;
    width: 46mm;
    top: 125mm;
    height: 12mm;
    display: flex;
    align-items: center;
    justify-content: center;
    color: #fff;
    font-weight: 600;
    font-size: 17.5pt;
    letter-spacing: 0.22em;
    text-indent: 0.22em;
    text-transform: uppercase;
  }

  .lower {
    left: 18mm;
    right: 18mm;
    top: 166mm;
    bottom: 28mm;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 3mm;
  }

  .hello {
    text-align: center;
    font-size: 15pt;
    font-weight: 600;
    color: var(--red);
  }

  .namebox {
    margin: 0 6mm;
    min-height: 24mm;
    box-sizing: border-box;
    padding: 2mm 6mm;
    border: 0.8mm dashed var(--orange);
    border-radius: 7mm;
    background: #fff8ec;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-direction: column;
    text-align: center;
  }

  .namebox .name {
    width: 100%;
    font-weight: 600;
    font-size: 34pt;
    line-height: 1.05;
    overflow-wrap: anywhere;
  }

  .namebox .car {
    font-size: 11pt;
    color: #4a5680;
    margin-top: 1mm;
  }

  .results {
    display: grid;
    grid-template-columns: repeat(var(--count), minmax(0, 1fr));
    gap: 4mm;
    margin-top: 3mm;
  }

  .bub {
    border-radius: 6mm;
    padding: 2.5mm 1mm;
    text-align: center;
    border: 0.6mm solid;
  }

  .bub svg {
    width: 8mm;
    height: 8mm;
    display: block;
    margin: 0 auto 0.5mm;
  }

  .bub .v {
    font-weight: 600;
    font-size: 16pt;
    line-height: 1.1;
    white-space: nowrap;
  }

  .bub .k {
    font-size: 8.5pt;
    font-weight: 600;
    margin-top: 0.6mm;
  }

  .b1 {
    border-color: var(--green);
    background: #ecf9f2;
  }

  .b1 .k {
    color: #1f8a57;
  }

  .b2 {
    border-color: var(--blue);
    background: #edf4fd;
  }

  .b2 .k {
    color: #2466b0;
  }

  .b3 {
    border-color: var(--purple);
    background: #f4effc;
  }

  .b3 .k {
    color: #6a3fb0;
  }

  .b4 {
    border-color: var(--red);
    background: #fdeeee;
  }

  .b4 .k {
    color: #c03030;
  }

  .foot {
    margin: auto 6mm 0;
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 8mm;
  }

  .where {
    font-size: 11pt;
    line-height: 1.4;
  }

  .where b {
    font-weight: 600;
  }

  .sig {
    width: 60mm;
    flex: none;
    border-top: 0.5mm solid var(--navy);
    padding-top: 1.2mm;
    text-align: center;
    font-size: 9.5pt;
    font-weight: 600;
    min-height: 1.2em;
  }

  .logo {
    left: 0;
    right: 0;
    top: 272mm;
    text-align: center;
  }

  .logo img {
    height: 5mm;
  }
</style>
