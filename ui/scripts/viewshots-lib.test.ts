/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { builtinViewId, builtinViewNames } from '../src/lib/views/viewIds.ts';
import {
  a4Size,
  allShots,
  CERTIFICATE_NAME,
  certificateCars,
  certificateDesigns,
  certificateDrivers,
  certificateResult,
  certificateShots,
  certificateTeams,
  certificateVariants,
  comparePictures,
  LAYOUT_NAME,
  layoutShots,
  differingPixels,
  liveShots,
  maskOf,
  maskPicture,
  previewShots,
  replayShots,
  sceneNames,
  unite,
  viewNames,
  viewSize,
  wideSize,
  TOLERANCE,
  OWN_DESIGN_NAME,
  type CertificateSeed,
  type Picture,
  type SceneTimes,
} from './viewshots-lib.ts';

const at: SceneTimes = { start_lights: 1000, racing: 20000, paused: 30000, finished: 60000 };

const withLanes = viewNames.filter((view) => view !== 'chaos' && view !== 'bracket');

describe('the shots', () => {
  it('know the eleven race views, nine of them with lanes', () => {
    expect(viewNames).toEqual(builtinViewNames);
    expect(withLanes).toHaveLength(9);
  });

  it('take each view at each scene of the sample race in both colour schemes at two sizes', () => {
    const files = new Set(previewShots(at).map((shot) => shot.file));
    for (const view of viewNames) {
      const own = viewSize(view);
      for (const scene of sceneNames) {
        for (const scheme of ['light', 'dark']) {
          for (const size of [own, wideSize]) {
            expect(files).toContain(`${view}-${scene}-${scheme}-${size.width}x${size.height}.png`);
          }
        }
        expect(files).toContain(`${view}-${scene}-neon-dark-${own.width}x${own.height}.png`);
      }
    }
  });

  it('open the sample race as a preview, paused at the scene, in the link of the preview', () => {
    const shot = previewShots(at).find((shot) => shot.file === 'tv-racing-dark-1920x1080.png');
    expect(shot).toMatchObject({
      set: 'preview',
      view: 'tv',
      scheme: 'dark',
      size: { width: 1920, height: 1080 },
      path: '/view/slotpilot-tv?preview=1&replay=0&replay_at=20000&replay_paused=on&mode=dark',
    });
    const neon = previewShots(at).find(
      (shot) => shot.file === 'sport-paused-neon-dark-1920x1080.png',
    );
    expect(neon?.path).toBe(
      '/view/slotpilot-sport?preview=1&replay=0&replay_at=30000&replay_paused=on&mode=dark&theme=slotpilot-neon',
    );
  });

  it('take the finish without the winner screen on the views with lanes', () => {
    const shots = previewShots(at).filter((shot) => shot.file.includes('-nowinner-'));
    expect(shots.map((shot) => shot.view).sort()).toEqual([...withLanes].sort());
    for (const shot of shots) {
      expect(shot.path).toContain(`replay_at=${at.finished}`);
      expect(shot.path).toContain('winner=off');
    }
  });

  it('take the variants: TV with two lanes and in German, the phone with one lane', () => {
    const paths = previewShots(at).map((shot) => shot.path);
    expect(paths).toContain(
      '/view/slotpilot-tv?preview=1&replay=0&replay_at=20000&replay_paused=on&mode=dark&lanes=1,3',
    );
    expect(paths).toContain(
      '/view/slotpilot-tv?preview=1&replay=0&replay_at=20000&replay_paused=on&mode=dark&lang=de',
    );
    expect(paths).toContain(
      '/view/slotpilot-phone?preview=1&replay=0&replay_at=20000&replay_paused=on&mode=dark&lanes=2',
    );
  });

  it('count 11 × 4 × 2 × 2 + 11 × 4 + 9 + 3 for the previews', () => {
    expect(previewShots(at)).toHaveLength(176 + 44 + 9 + 3);
  });

  it('replay the sample race on each view on its own, paused while racing, not as a preview', () => {
    const shots = replayShots(at);
    expect(shots.map((shot) => shot.view)).toEqual([...viewNames]);
    for (const shot of shots) {
      expect(shot.file).toBe(`replay-${shot.view}-dark.png`);
      // The phone with lanes chosen, else it asks for them over the replay.
      const lanes = shot.view === 'phone' ? '&lanes=1,2' : '';
      expect(shot.path).toBe(
        `/view/slotpilot-${shot.view}?replay=0&replay_at=${at.racing}&replay_paused=on&mode=dark${lanes}`,
      );
      expect(shot.size).toEqual(viewSize(shot.view));
      // The chaos button armed, else its arm screen covers the replay.
      expect(shot.arm).toBe(shot.view === 'chaos');
      expect(shot.login).toBe(false);
    }
  });

  it('take every view live in setup, logged out, and the cases around it', () => {
    const shots = liveShots();
    const files = shots.map((shot) => shot.file);
    for (const view of viewNames) expect(files).toContain(`live-${view}-dark.png`);
    const byFile = new Map(shots.map((shot) => [shot.file, shot]));
    expect(byFile.get('live-tv-no-logo-dark.png')?.path).toBe(
      '/view/slotpilot-tv?mode=dark&track_logo=off',
    );
    expect(byFile.get('live-tv-sound-dark.png')?.path).toBe(
      '/view/slotpilot-tv?mode=dark&sound=on',
    );
    expect(byFile.get('live-phone-pick-dark.png')?.path).toBe('/view/slotpilot-phone?mode=dark');
    expect(byFile.get('live-phone-no-lanes-dark.png')?.path).toBe(
      '/view/slotpilot-phone?mode=dark&lanes=9',
    );
    expect(byFile.get('live-chaos-dark.png')).toMatchObject({ arm: false, login: false });
    expect(byFile.get('live-chaos-armed-dark.png')).toMatchObject({ arm: true, login: false });
    for (const view of ['tv', 'phone', 'chaos', 'bracket']) {
      expect(byFile.get(`live-${view}-commands-dark.png`)).toMatchObject({ login: true });
    }
    // The connection lost on the armed chaos button, after all others.
    expect(shots.at(-1)).toMatchObject({
      file: 'live-chaos-lost-dark.png',
      arm: true,
      lost: true,
    });
    expect(shots.filter((shot) => shot.lost)).toHaveLength(1);
    expect(shots.every((shot) => shot.set === 'live' && shot.scheme === 'dark')).toBe(true);
  });

  it('take the seeded layout of its own like a view, by its id, at each scene and variant', () => {
    const shots = layoutShots(at, 'club-layout/layout');
    const files = new Set(shots.map((shot) => shot.file));
    expect(LAYOUT_NAME).toBe('layout');
    expect(viewNames).not.toContain(LAYOUT_NAME);
    for (const scene of sceneNames) {
      for (const scheme of ['light', 'dark']) {
        for (const size of ['1920x1080', '1280x720']) {
          expect(files).toContain(`layout-${scene}-${scheme}-${size}.png`);
        }
      }
      // Upright and on a phone, its other variants.
      expect(files).toContain(`layout-${scene}-dark-1080x1920.png`);
      expect(files).toContain(`layout-${scene}-dark-390x844.png`);
      expect(files).toContain(`layout-${scene}-neon-dark-1920x1080.png`);
    }
    expect(files).toContain('layout-finished-nowinner-dark-1920x1080.png');
    expect(shots).toHaveLength(16 + 8 + 4 + 1);
    expect(files.size).toBe(shots.length);
    for (const shot of shots) {
      expect(shot).toMatchObject({ set: 'preview', view: LAYOUT_NAME, login: false, arm: false });
      expect(shot.path).toMatch(
        /^\/view\/club-layout\/layout\?preview=1&replay=0&replay_at=\d+&replay_paused=on&mode=/,
      );
    }
    const neon = shots.find((shot) => shot.file === 'layout-paused-neon-dark-1920x1080.png');
    expect(neon?.path).toBe(
      '/view/club-layout/layout?preview=1&replay=0&replay_at=30000&replay_paused=on&mode=dark&theme=slotpilot-neon',
    );
  });

  it('take the layout in set A after the views built in, the 264 others as before', () => {
    const shots = allShots(at, 'club-layout/layout');
    const builtin = [...previewShots(at), ...replayShots(at), ...liveShots()];
    expect(builtin).toHaveLength(264);
    expect(shots).toHaveLength(264 + 29);
    expect(shots.filter((shot) => shot.view !== LAYOUT_NAME)).toEqual(builtin);
    const previews = shots.filter((shot) => shot.set === 'preview');
    expect(previews.slice(-29)).toEqual(layoutShots(at, 'club-layout/layout'));
    expect(shots.findIndex((shot) => shot.set !== 'preview')).toBe(previews.length);
  });

  it('give every picture a name of its own', () => {
    const files = allShots(at, 'club-layout/layout').map((shot) => shot.file);
    expect(new Set(files).size).toBe(files.length);
    expect(files.every((file) => /^[a-z0-9_-]+\.png$/.test(file))).toBe(true);
  });
});

/** The designs built in as the app lists them (`designs` in
 * `src/lib/certificates.ts`), read from its source, as the module does not
 * load under the scripts' types. */
const designs = (() => {
  const source = readFileSync(new URL('../src/lib/certificates.ts', import.meta.url), 'utf8');
  const list = /export const designs[^=]*= \[([^\]]*)\]/.exec(source)?.[1] ?? '';
  return [...list.matchAll(/'([a-z]+)'/g)].map((match) => match[1]);
})();

const seed: CertificateSeed = {
  race: 3,
  otherTrack: 4,
  team: 5,
  series: 2,
  own: 'club-starter',
};

describe('the certificates', () => {
  it('know the designs built in, in the order the print view offers them', () => {
    expect(designs).toHaveLength(5);
    expect(certificateDesigns).toEqual(designs);
  });

  it("take each design built in and the starter design of one's own in each variant", () => {
    const files = certificateShots(seed).map((shot) => shot.file);
    expect(certificateVariants.map(({ name }) => name)).toEqual([
      'race-1',
      'race-3',
      'team-1',
      'series-1',
      'race-1-no-track-logo',
    ]);
    expect(files).toHaveLength((designs.length + 1) * certificateVariants.length);
    for (const design of [...designs, OWN_DESIGN_NAME]) {
      for (const { name } of certificateVariants) {
        expect(files).toContain(`certificate-${design}-${name}.png`);
      }
    }
  });

  it('open the print view of the result, series or design, light, logged out, upright A4', () => {
    const shots = certificateShots(seed);
    const find = (file: string) => shots.find((shot) => shot.file === file);
    expect(find('certificate-classic-race-1.png')).toMatchObject({
      set: 'certificate',
      view: CERTIFICATE_NAME,
      path: '/results/3/certificates',
      size: a4Size,
      scheme: 'light',
      login: false,
      certificate: { design: 'classic', sheet: 0 },
    });
    expect(find('certificate-retro-race-3.png')?.certificate).toEqual({
      design: 'retro',
      sheet: 2,
    });
    expect(find('certificate-kids-team-1.png')?.path).toBe('/results/5/certificates');
    expect(find('certificate-minimal-series-1.png')?.path).toBe('/race-days/series/2/certificates');
    expect(find('certificate-motorsport-race-1-no-track-logo.png')?.path).toBe(
      '/results/4/certificates',
    );
    expect(find('certificate-own-team-1.png')?.certificate).toEqual({
      design: 'club-starter',
      sheet: 0,
    });
    expect(a4Size).toEqual({ width: 794, height: 1123 });
  });

  it('give each picture a name of its own, apart from the race views', () => {
    const files = [
      ...allShots(at, 'club-layout').map((shot) => shot.file),
      ...certificateShots(seed).map((shot) => shot.file),
    ];
    expect(new Set(files).size).toBe(files.length);
    expect(files.every((file) => /^[a-z0-9_-]+\.png$/.test(file))).toBe(true);
  });
});

describe('certificateResult', () => {
  const track = {
    id: 'club-track',
    name: 'Club track',
    uuid: '6f1c1b52-5d0c-4c43-9d0e-3a0b8f1f2a11',
  };

  it('names the track with its UUID, by which the service finds its logo', () => {
    expect(certificateResult(track).track).toEqual(track);
    expect(certificateResult(track, true).track).toEqual(track);
  });

  it('is a race of the four drivers in order, each with a car, on its lane, with 10 laps', () => {
    const file = certificateResult(track);
    expect(file).toMatchObject({
      format: 'slotpilot.result',
      version: 1,
      kind: 'race',
      heat: null,
      track,
      length: { kind: 'laps', laps: 10 },
      events: [],
    });
    expect(file.entries.map((entry) => entry.position)).toEqual([1, 2, 3, 4]);
    expect(file.entries.map((entry) => entry.driver?.name)).toEqual(
      certificateDrivers.map((driver) => `${driver.first_name} ${driver.last_name}`),
    );
    expect(file.entries.map((entry) => entry.car?.name)).toEqual(
      certificateCars.map((car) => car.name),
    );
    expect(file.entries.map((entry) => entry.lane)).toEqual([1, 2, 3, 4]);
    expect(file.entries.every((entry) => entry.team === undefined)).toBe(true);
  });

  it('has lap times that add up to the time, the best the shortest, the winner first', () => {
    const { entries } = certificateResult(track);
    for (const entry of entries) {
      expect(entry.lap_times_s).toHaveLength(entry.laps);
      const sum = entry.lap_times_s.reduce((a, b) => a + b, 0);
      expect(entry.time_s).toBeCloseTo(sum, 6);
      expect(entry.best_lap_s).toBe(Math.min(...entry.lap_times_s));
    }
    const times = entries.map((entry) => entry.time_s ?? Infinity);
    expect(times).toEqual([...times].sort((a, b) => a - b));
  });

  it('gives the third place a long name, to fit', () => {
    const third = certificateResult(track).entries[2].driver?.name ?? '';
    expect(third.length).toBeGreaterThan(25);
  });

  it('with teams: each saved team with its drivers, the first of them started', () => {
    const { entries } = certificateResult(track, true);
    expect(entries).toHaveLength(certificateTeams.length);
    for (const [i, entry] of entries.entries()) {
      const team = certificateTeams[i];
      expect(entry.position).toBe(i + 1);
      expect(entry.team).toMatchObject({ name: team.name, short_name: team.short_name });
      expect(entry.team?.id).toBeTypeOf('number');
      expect(entry.drivers?.map((driver) => driver.name)).toEqual(
        team.members.map(
          (m) => `${certificateDrivers[m].first_name} ${certificateDrivers[m].last_name}`,
        ),
      );
      expect(entry.driver).toEqual(entry.drivers?.[0]);
    }
  });
});

describe('viewSize', () => {
  it('is the size the view is made for', () => {
    expect(viewSize('phone')).toEqual({ width: 390, height: 844 });
    expect(viewSize('tower')).toEqual({ width: 1080, height: 1920 });
    expect(viewSize('tv')).toEqual({ width: 1920, height: 1080 });
    expect(viewSize('chaos')).toEqual({ width: 1920, height: 1080 });
  });
});

/** A picture of `width` × `height` pixels, all of `rgba`. */
function plain(width: number, height: number, rgba = [10, 20, 30, 255]): Picture {
  const data = new Uint8ClampedArray(width * height * 4);
  for (let i = 0; i < data.length; i += 4) data.set(rgba, i);
  return { width, height, data };
}

/** `picture` with the pixel at `x`, `y` set to `rgba`. */
function withPixel(picture: Picture, x: number, y: number, rgba: number[]): Picture {
  const data = new Uint8ClampedArray(picture.data);
  data.set(rgba, (y * picture.width + x) * 4);
  return { ...picture, data };
}

describe('the comparison', () => {
  it('finds two equal pictures the same', () => {
    expect(comparePictures(plain(4, 3), plain(4, 3), null)).toMatchObject({
      result: 'same',
      differing: 0,
      masked: 0,
    });
  });

  it('finds one pixel that differs, in any channel', () => {
    const a = plain(4, 3);
    for (const rgba of [
      [13, 20, 30, 255],
      [10, 17, 30, 255],
      [10, 20, 33, 255],
      [10, 20, 30, 252],
    ]) {
      const b = withPixel(a, 2, 1, rgba);
      const compared = comparePictures(a, b, null);
      expect(compared).toMatchObject({ result: 'differs', differing: 1, masked: 0 });
      expect([...(compared.diff ?? [])]).toEqual([0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0]);
    }
  });

  it('lets the noise of drawing pass: up to TOLERANCE in each channel, or more if asked', () => {
    expect(TOLERANCE).toBe(2);
    const a = plain(4, 3);
    const b = withPixel(withPixel(a, 0, 0, [12, 18, 32, 253]), 3, 2, [9, 21, 30, 255]);
    expect(comparePictures(a, b, null)).toMatchObject({ result: 'same', differing: 0 });
    expect(comparePictures(a, b, null, 0)).toMatchObject({ result: 'differs', differing: 2 });
    expect(comparePictures(a, b, null, 1)).toMatchObject({ result: 'differs', differing: 1 });
    expect([...(differingPixels(a, b, 1) ?? [])]).toEqual([1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
  });

  it('lets a difference pass where the mask covers it, and not elsewhere', () => {
    const a = plain(4, 3);
    const mask = new Uint8Array(12);
    mask[6] = 1;
    expect(comparePictures(a, withPixel(a, 2, 1, [0, 0, 0, 255]), mask)).toMatchObject({
      result: 'masked',
      differing: 0,
      masked: 1,
    });
    expect(comparePictures(a, withPixel(a, 3, 1, [0, 0, 0, 255]), mask)).toMatchObject({
      result: 'differs',
      differing: 1,
      masked: 0,
    });
  });

  it('tells pictures of another size apart', () => {
    expect(comparePictures(plain(4, 3), plain(3, 4), null)).toMatchObject({
      result: 'size',
      diff: null,
    });
    expect(differingPixels(plain(4, 3), plain(4, 4))).toBeNull();
  });

  it('keeps a mask as a picture and reads it back', () => {
    const mask = new Uint8Array([0, 1, 1, 0, 0, 0]);
    const picture = maskPicture(mask, 3, 2);
    expect(picture.width).toBe(3);
    expect(picture.height).toBe(2);
    expect([...maskOf(picture)]).toEqual([...mask]);
  });

  it('unites masks, leaving out those that are missing', () => {
    const one = new Uint8Array([1, 0, 0]);
    const two = new Uint8Array([0, 0, 1]);
    expect([...unite(3, [one, null, two])]).toEqual([1, 0, 1]);
    expect([...unite(3, [])]).toEqual([0, 0, 0]);
  });
});

describe('the scripts that take pictures', () => {
  it('open each view at its id, never at an older name', () => {
    const shots = [...previewShots(at), ...replayShots(at), ...liveShots()];
    for (const shot of shots) {
      expect(shot.path.startsWith(`/view/${builtinViewId(shot.view)}?`)).toBe(true);
    }
  });

  it('build every address of a view by its id', () => {
    for (const file of ['screenshots.ts', 'viewshots.ts', 'viewshots-lib.ts']) {
      const source = readFileSync(new URL(file, import.meta.url), 'utf8');
      for (const name of builtinViewNames) {
        expect(source, file).not.toMatch(new RegExp(`/view/${name}\\b`));
      }
      // A view's address starts with `/view/` only where it is built from
      // its id (`viewPath`), or from the id of a view of a package,
      // `<package>/<part>`, each part encoded: one the service gave a
      // seeded layout, or a plugin's.
      const written = source.match(/[`'"]\/view\/[^`'"]*/g) ?? [];
      expect(written, file).toEqual(
        written.filter(
          (path) =>
            path.startsWith('`/view/${builtinViewId(') || /^`\/view\/\$\{\w+\.split\($/.test(path),
        ),
      );
    }
  });
});
