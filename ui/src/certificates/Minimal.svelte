<script lang="ts">
  // Minimal certificate in the Swiss style: black on white, a grid of
  // numbered rows and one red accent.

  import { digitScale, ordinal, placeAndDate } from '../lib/certificates';
  import { fit } from '../lib/fit';
  import type { DesignProps } from './props';

  let { certificate, texts, subtitle, logo, language, t }: DesignProps = $props();

  const place = $derived(ordinal(certificate.place, language, t));
  /** The rows' numbers: the result's row only if there are values. */
  const rows = $derived(
    ['document', 'event', 'placing', 'driver', ...(certificate.stats.length > 0 ? ['result'] : [])]
      .concat('confirmed')
      .reduce<Record<string, string>>((numbers, row, index) => {
        numbers[row] = String(index + 1).padStart(2, '0');
        return numbers;
      }, {}),
  );
</script>

<div class="page">
  <div class="grid">
    <div class="top">
      <div class="mark"></div>
      {#if logo}<img class="track-logo" src={logo} alt="" />{/if}
      <div class="meta">
        {#if texts.location}<div>{texts.location}</div>{/if}
        {#if texts.date}<div>{texts.date}</div>{/if}
      </div>
    </div>

    <div class="row thick">
      <div class="lbl"><b>{rows.document}</b>{t('certificate.row.document')}</div>
      <div class="val"><h1 use:fit={{ key: language }}>{t('certificate.title')}</h1></div>
    </div>

    <div class="row gap">
      <div class="lbl"><b>{rows.event}</b>{t('certificate.row.event')}</div>
      <div class="val event">
        <div use:fit={{ key: texts.event, min: 0.6 }}>{texts.event}</div>
        {#if subtitle}<span use:fit={{ key: subtitle, min: 0.6 }}>{subtitle}</span>{/if}
      </div>
    </div>

    <div class="row gap place-row">
      <div class="lbl"><b>{rows.placing}</b>{t('certificate.row.placing')}</div>
      <div class="val place" style:--digits={digitScale(place[0].length)}>
        <div class="digits">
          {place[0]}{#if place[1] === '.'}<i class="dot"></i>{:else}<i class="suffix">
              {place[1]}
            </i>{/if}<span class="word">{t('certificate.place')}</span>
        </div>
      </div>
    </div>

    <div class="row">
      <div class="lbl">
        <b>{rows.driver}</b>{t(
          certificate.team ? 'certificate.row.team' : 'certificate.row.driver',
        )}
      </div>
      <div class="val">
        <div class="driver" use:fit={{ key: certificate.name, min: 0.55 }}>{certificate.name}</div>
        {#if certificate.drivers.length > 0}
          <div class="car">{certificate.drivers.join(', ')}</div>
        {/if}
        {#if certificate.car}<div class="car">{certificate.car}</div>{/if}
      </div>
    </div>

    {#if certificate.stats.length > 0}
      <div class="row gap">
        <div class="lbl"><b>{rows.result}</b>{t('certificate.row.result')}</div>
        <div class="val">
          <table>
            <tbody>
              {#each certificate.stats as stat (stat.id)}
                <tr>
                  <td class="k">{t(`certificate.stat.${stat.id}`)}</td>
                  <td class="v">{stat.value}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>
    {/if}

    <div class="row small-gap">
      <div class="lbl"><b>{rows.confirmed}</b>{t('certificate.row.confirmed')}</div>
      <div class="val">
        <div class="sigrow">
          <div class="sig place-date">{placeAndDate(texts, t)}</div>
          <div class="sig"></div>
        </div>
        <div class="siglbl">
          <div class="place-date">{t('certificate.where_when_short')}</div>
          <div>{texts.signature}</div>
        </div>
      </div>
    </div>
  </div>
  <div class="foot">
    <div>{t('certificate.made_with')}</div>
    <img src="/logo-light.svg" alt="SlotPilot" />
  </div>
</div>

<style>
  .page {
    --ink: #111;
    --mute: #767676;
    --red: #e0301e;
    position: relative;
    width: 210mm;
    height: 297mm;
    overflow: hidden;
    background: #fff;
    color: var(--ink);
    font-family: 'Inter', 'Helvetica Neue', Helvetica, Arial, sans-serif;
  }

  /* Rows of a label and a value under a rule; the place takes what the
     others leave, so long names do not push the rows off the page. */
  .grid {
    position: absolute;
    left: 20mm;
    right: 20mm;
    top: 20mm;
    bottom: 28mm;
    display: flex;
    flex-direction: column;
  }

  .row {
    flex: none;
    display: grid;
    grid-template-columns: 42mm minmax(0, 1fr);
    column-gap: 8mm;
    border-top: 0.15mm solid var(--ink);
  }

  .row.thick {
    border-top-width: 0.35mm;
  }

  .row.gap {
    margin-top: 7mm;
  }

  .row.small-gap {
    margin-top: 5mm;
  }

  .place-row {
    flex: 0 1 88mm;
    min-height: 50mm;
  }

  .lbl {
    font-size: 8pt;
    line-height: 1.3;
    color: var(--mute);
    padding-top: 2.4mm;
  }

  .lbl b {
    color: var(--ink);
    font-weight: 700;
    margin-right: 1.5mm;
  }

  .val {
    padding-top: 2mm;
    min-width: 0;
  }

  .top {
    flex: none;
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    height: 16mm;
  }

  .top .mark {
    width: 6mm;
    height: 6mm;
    background: var(--red);
  }

  /* Beside the mark, aligned with the values below. */
  .top .track-logo {
    position: absolute;
    left: 50mm;
    top: 0;
    width: 70mm;
    height: 12mm;
    object-fit: contain;
    object-position: left top;
  }

  .top .meta {
    font-size: 8pt;
    line-height: 1.35;
    text-align: right;
    color: var(--mute);
  }

  h1 {
    /* The sheet's font, not the interface's heading font. */
    font-family: inherit;
    margin: 0;
    font-size: 44pt;
    font-weight: 700;
    letter-spacing: -0.02em;
    line-height: 1;
  }

  .event {
    font-size: 20pt;
    line-height: 1.15;
    font-weight: 700;
    letter-spacing: -0.01em;
  }

  .event span {
    display: block;
    font-weight: 400;
    color: var(--mute);
  }

  .place {
    position: relative;
    container-type: size;
    padding: 0;
  }

  /* The number stands 14 mm above the next rule, as big as the row
     allows. */
  .place .digits {
    position: absolute;
    left: -2.5mm;
    bottom: 14mm;
    font-size: calc(min(290pt, (100cqh - 16mm) / 0.73) * var(--digits));
    font-weight: 700;
    letter-spacing: -0.06em;
    line-height: 0.73;
    white-space: nowrap;
  }

  .place .digits .dot {
    display: inline-block;
    width: 0.165em;
    height: 0.165em;
    margin-left: 0.09em;
    background: var(--red);
  }

  .place .digits .suffix {
    font-style: normal;
    color: var(--red);
    font-size: 0.3em;
    letter-spacing: 0;
    margin-left: 0.15em;
  }

  .place .word {
    font-size: 26pt;
    font-weight: 700;
    letter-spacing: -0.01em;
    margin-left: 6mm;
  }

  .driver {
    font-size: 34pt;
    font-weight: 700;
    letter-spacing: -0.025em;
    line-height: 1.05;
    overflow-wrap: anywhere;
  }

  .car {
    font-size: 11pt;
    color: var(--mute);
    margin-top: 1.5mm;
  }

  table {
    border-collapse: collapse;
    width: 100%;
    font-size: 11pt;
  }

  td {
    padding: 1.6mm 0;
    border-bottom: 0.15mm solid #c8c8c8;
    vertical-align: baseline;
  }

  tr:last-child td {
    border-bottom: none;
  }

  td.k {
    color: var(--mute);
    width: 40%;
  }

  td.v {
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .sigrow {
    display: flex;
    gap: 8mm;
    align-items: flex-end;
    height: 22mm;
  }

  .sig {
    flex: 1;
    min-width: 0;
    border-bottom: 0.35mm solid var(--ink);
    height: 100%;
  }

  .sig.place-date {
    flex: 1.4;
    font-size: 11pt;
    display: flex;
    align-items: flex-end;
    padding-bottom: 1.5mm;
    box-sizing: border-box;
  }

  .siglbl {
    display: flex;
    gap: 8mm;
    font-size: 8pt;
    color: var(--mute);
    padding-top: 1.5mm;
  }

  .siglbl div {
    flex: 1;
  }

  .siglbl .place-date {
    flex: 1.4;
  }

  .foot {
    position: absolute;
    left: 20mm;
    right: 20mm;
    bottom: 20mm;
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    font-size: 7.5pt;
    color: var(--mute);
  }

  .foot img {
    height: 4.5mm;
    display: block;
  }
</style>
