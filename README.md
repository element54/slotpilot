# SlotPilot – Requirements and Drafts

Originally exported from the Claude project documents on 5 December 2026. Since then the files here are the original; the Claude project documents are no longer maintained.

## Contents

```
docs/
  anforderungen.md              Requirements document, in German
  entwuerfe/
    index.html                  Overview of all 8 race views with previews
    1-tv-grossbild.html         1  TV big screen (1600 × 900)
    2-timing-tower.html         2  Timing tower (1280 × 800)
    3-fahrer-cockpit.html       3  Driver cockpit (1280 × 800)
    4-analyse.html              4  Analysis view (1280 × 800)
    5-handy.html                5  Phone view (390 × 844)
    A1-analog-sportinstrumente.html   A1 Analog: sports gauges (1600 × 900)
    A2-analog-chronograph.html        A2 Analog: chronograph (1600 × 900)
    A3-analog-vintage-tafel.html      A3 Analog: vintage board (1600 × 900)
    screenshots/*.png           PNG of each view at its native size
    quelle/*.dc.html, canvas.json   Original templates with placeholders ({{…}}, <sc-for>) and demo data
private/                        CONFIDENTIAL: material on the legacy controller
```

The HTML files under `docs/entwuerfe/` are fully rendered and static, and open offline in any browser. The fonts (Inter, JetBrains Mono, Oswald, SIL Open Font License) are embedded. The drafts are in German, like the UI.

## Important: `docs/` and `private/` stay local

Both folders are listed in `.gitignore` and are not checked in. `private/` is confidential.

Notes for Claude Code are in `CLAUDE.md`.

## License

SlotPilot is licensed under the GNU General Public License, version 3 or (at your option) any later version (GPL-3.0-or-later). See `LICENSE`.
