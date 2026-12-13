import { describe, expect, it } from 'vitest';
import {
  fitWithin,
  MAX_PHOTO_EDGE,
  photoKind,
  photoPlan,
  photoProblemKey,
  SHRINK_ABOVE_BYTES,
} from './photo';
import { MAX_PHOTO_BYTES } from './api';

const bytes = (text: string) => new Uint8Array([...text].map((c) => c.charCodeAt(0)));
/** The start of an ISO media file with the brand `brand`. */
const ftyp = (brand: string) => bytes(`\0\0\0\x18ftyp${brand}\0\0\0\0`);
const JPEG = new Uint8Array([0xff, 0xd8, 0xff, 0xe0]);
const PNG = bytes('\x89PNG\r\n\x1a\n');
const WEBP = bytes('RIFF\x24\0\0\0WEBPVP8 ');

describe('photoKind', () => {
  it('knows JPEG, PNG and WebP by their first bytes', () => {
    expect(photoKind('a.bin', '', JPEG)).toBe('jpeg');
    expect(photoKind('a.bin', '', PNG)).toBe('png');
    expect(photoKind('a.bin', '', WEBP)).toBe('webp');
  });

  it('knows HEIC and HEIF by their brand, whatever the name says', () => {
    for (const brand of ['heic', 'heix', 'mif1', 'msf1', 'hevc']) {
      expect(photoKind('IMG_0001.jpg', '', ftyp(brand))).toBe('heic');
    }
    // An MP4 video is an ISO media file too, but no photo.
    expect(photoKind('clip.mp4', 'video/mp4', ftyp('isom'))).toBeNull();
  });

  it('takes the type or the name of a HEIC file when its bytes are unknown', () => {
    expect(photoKind('IMG_0001.HEIC', '', new Uint8Array())).toBe('heic');
    expect(photoKind('photo.heif', '', new Uint8Array())).toBe('heic');
    expect(photoKind('photo', 'image/heic', new Uint8Array())).toBe('heic');
    expect(photoKind('photo', 'image/heif-sequence', new Uint8Array())).toBe('heic');
  });

  it('knows SVG drawings by their type or name and their text', () => {
    expect(photoKind('logo.svg', '', bytes('<svg xmlns="http'))).toBe('svg');
    expect(photoKind('logo', 'image/svg+xml', bytes('<?xml version='))).toBe('svg');
    expect(photoKind('logo.SVG', '', bytes('\xef\xbb\xbf\n  <!-- by'))).toBe('svg');
    // Named SVG, but no text: no drawing.
    expect(photoKind('logo.svg', 'image/svg+xml', PNG)).toBe('png');
    expect(photoKind('logo.svg', '', bytes('GIF89a'))).toBeNull();
    // Markup that does not say SVG.
    expect(photoKind('page.html', 'text/html', bytes('<html>'))).toBeNull();
  });

  it('refuses anything else', () => {
    expect(photoKind('a.gif', 'image/gif', bytes('GIF89a'))).toBeNull();
    expect(photoKind('a.jpg', 'image/jpeg', new Uint8Array())).toBeNull();
  });
});

describe('photoPlan', () => {
  it('refuses files over the limit before reading them', () => {
    expect(photoPlan('jpeg', MAX_PHOTO_BYTES + 1)).toEqual({
      action: 'refuse',
      reason: 'too_large',
    });
    expect(photoPlan('heic', MAX_PHOTO_BYTES + 1)).toEqual({
      action: 'refuse',
      reason: 'too_large',
    });
  });

  it('refuses files that are no photo', () => {
    expect(photoPlan(null, 1000)).toEqual({ action: 'refuse', reason: 'unsupported' });
  });

  it('always converts HEIC to JPEG, which every browser shows', () => {
    expect(photoPlan('heic', 1000)).toEqual({ action: 'convert', type: 'image/jpeg' });
    expect(photoPlan('heic', MAX_PHOTO_BYTES)).toEqual({ action: 'convert', type: 'image/jpeg' });
  });

  it('sends SVG drawings as they are, never converted or scaled', () => {
    expect(photoPlan('svg', 100)).toEqual({ action: 'send' });
    expect(photoPlan('svg', MAX_PHOTO_BYTES)).toEqual({ action: 'send' });
    expect(photoPlan('svg', MAX_PHOTO_BYTES + 1)).toEqual({
      action: 'refuse',
      reason: 'too_large',
    });
  });

  it('sends small photos as they are', () => {
    for (const kind of ['jpeg', 'png', 'webp'] as const) {
      expect(photoPlan(kind, SHRINK_ABOVE_BYTES)).toEqual({ action: 'send' });
    }
  });

  it('shrinks large photos before sending, keeping transparency of PNGs', () => {
    expect(photoPlan('jpeg', SHRINK_ABOVE_BYTES + 1)).toEqual({
      action: 'convert',
      type: 'image/jpeg',
    });
    expect(photoPlan('webp', MAX_PHOTO_BYTES)).toEqual({ action: 'convert', type: 'image/jpeg' });
    expect(photoPlan('png', SHRINK_ABOVE_BYTES + 1)).toEqual({
      action: 'convert',
      type: 'image/png',
    });
  });
});

describe('fitWithin', () => {
  it('scales the longest edge down to the limit, keeping the aspect ratio', () => {
    expect(fitWithin(4032, 3024)).toEqual({ width: MAX_PHOTO_EDGE, height: 768 });
    expect(fitWithin(3024, 4032)).toEqual({ width: 768, height: MAX_PHOTO_EDGE });
    expect(fitWithin(8000, 10)).toEqual({ width: MAX_PHOTO_EDGE, height: 1 });
  });

  it('leaves small images as they are', () => {
    expect(fitWithin(800, 600)).toEqual({ width: 800, height: 600 });
    expect(fitWithin(MAX_PHOTO_EDGE, MAX_PHOTO_EDGE)).toEqual({
      width: MAX_PHOTO_EDGE,
      height: MAX_PHOTO_EDGE,
    });
  });
});

describe('photoProblemKey', () => {
  it('names a text for every problem', () => {
    expect(photoProblemKey('too_large')).toBe('api_error.photo_too_large');
    expect(photoProblemKey('unsupported')).toBe('api_error.unsupported_photo');
    expect(photoProblemKey('convert_failed')).toBe('roster.photo_convert_failed');
  });
});
