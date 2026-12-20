// Driver photos as phones take them: often HEIC (iPhones), which few
// browsers show, and many megapixels large. HEIC is converted to JPEG here
// in the browser, with a decoder shipped with the app (libheif, loaded only
// when a HEIC file is chosen), and large photos are scaled down before they
// are sent. The service scales down again whatever is still too large.
// SVG drawings are sent as they are: they scale by themselves, and the
// service makes them safe.

import { limits } from './limits';
import { MAX_PHOTO_BYTES } from './api';

/** The longest edge of a stored photo, in pixels; the same as the service's. */
export const MAX_PHOTO_EDGE = limits.photo_edge;

/** Photos up to this size are sent as they are; the service scales them if needed. */
export const SHRINK_ABOVE_BYTES = 2 * 1024 * 1024;

/** The JPEG quality of a converted photo. */
const JPEG_QUALITY = 0.85;

type PhotoKind = 'jpeg' | 'png' | 'webp' | 'heic' | 'svg';

type PhotoPlan =
  | { action: 'send' }
  | { action: 'convert'; type: 'image/jpeg' | 'image/png' }
  | { action: 'refuse'; reason: 'too_large' | 'unsupported' };

/** How many bytes of a file `photoKind` looks at. */
const HEAD_BYTES = 16;

/** What a file input offers to choose: the photos `photoKind` knows. */
export const PHOTO_ACCEPT =
  'image/jpeg,image/png,image/webp,image/svg+xml,.svg,image/heic,image/heif,.heic,.heif';

/** What a guest's camera or gallery may give: photos, no drawings. */
export const CAMERA_ACCEPT = 'image/jpeg,image/png,image/webp,image/heic,image/heif,.heic,.heif';

/** Whether `head` begins (after a byte order mark and blanks) with `<`,
 * as an SVG file does. */
function startsAsMarkup(head: Uint8Array): boolean {
  let at = startsWith(head, [0xef, 0xbb, 0xbf]) ? 3 : 0;
  while (at < head.length && [0x20, 0x09, 0x0a, 0x0d].includes(head[at])) at++;
  return head[at] === 0x3c;
}

/** Brands of ISO media files that hold HEIF images (HEIC is HEIF with HEVC). */
const HEIF_BRANDS = [
  'heic',
  'heix',
  'heim',
  'heis',
  'hevc',
  'hevx',
  'hevm',
  'hevs',
  'mif1',
  'msf1',
];
const HEIF_TYPES = ['image/heic', 'image/heif', 'image/heic-sequence', 'image/heif-sequence'];

function startsWith(head: Uint8Array, bytes: number[], offset = 0): boolean {
  return bytes.every((byte, i) => head[offset + i] === byte);
}

const ascii = (text: string) => [...text].map((c) => c.charCodeAt(0));

/**
 * What a file is, from its first bytes (`head`, at least `HEAD_BYTES`),
 * else for HEIC from its type or name, since browsers often give HEIC
 * files no type; an SVG drawing is text beginning with `<` whose type or
 * name says SVG (the service checks it); `null` for anything that is no
 * photo.
 */
export function photoKind(name: string, type: string, head: Uint8Array): PhotoKind | null {
  if (startsWith(head, [0xff, 0xd8, 0xff])) return 'jpeg';
  if (startsWith(head, [0x89, ...ascii('PNG\r\n\x1a\n')])) return 'png';
  if (startsWith(head, ascii('RIFF')) && startsWith(head, ascii('WEBP'), 8)) return 'webp';
  if (startsWith(head, ascii('ftyp'), 4)) {
    const brand = String.fromCharCode(...head.slice(8, 12));
    return HEIF_BRANDS.includes(brand) ? 'heic' : null;
  }
  if (startsAsMarkup(head)) {
    return type.toLowerCase() === 'image/svg+xml' || /\.svgz?$/i.test(name) ? 'svg' : null;
  }
  if (head.length < HEAD_BYTES) {
    if (HEIF_TYPES.includes(type.toLowerCase()) || /\.hei[cf]$/i.test(name)) return 'heic';
  }
  return null;
}

/** What to do with a photo of `kind` and `size` bytes before sending it. */
export function photoPlan(kind: PhotoKind | null, size: number): PhotoPlan {
  if (size > MAX_PHOTO_BYTES) return { action: 'refuse', reason: 'too_large' };
  if (kind === null) return { action: 'refuse', reason: 'unsupported' };
  if (kind === 'heic') return { action: 'convert', type: 'image/jpeg' };
  // A drawing is never decoded or scaled here.
  if (kind === 'svg') return { action: 'send' };
  if (size <= SHRINK_ABOVE_BYTES) return { action: 'send' };
  return { action: 'convert', type: kind === 'png' ? 'image/png' : 'image/jpeg' };
}

/** The size of an image of `width` × `height` scaled to fit `MAX_PHOTO_EDGE`. */
export function fitWithin(width: number, height: number): { width: number; height: number } {
  const scale = Math.min(1, MAX_PHOTO_EDGE / Math.max(width, height));
  return {
    width: Math.max(1, Math.round(width * scale)),
    height: Math.max(1, Math.round(height * scale)),
  };
}

/** Why a photo was not prepared. */
export class PhotoProblem extends Error {
  constructor(readonly reason: 'too_large' | 'unsupported' | 'convert_failed') {
    super(reason);
  }
}

/** A decoded image, ready to draw. */
interface Decoded {
  source: CanvasImageSource;
  width: number;
  height: number;
  close: () => void;
}

/** Decodes a HEIC file with libheif, turned upright as the file says. */
async function decodeHeic(file: Blob): Promise<Decoded> {
  const [{ default: load }, buffer] = await Promise.all([
    import('libheif-js/libheif-wasm/libheif-bundle.mjs'),
    file.arrayBuffer(),
  ]);
  const libheif = load();
  const decoder = new libheif.HeifDecoder();
  const images = decoder.decode(new Uint8Array(buffer));
  const image = images.find((candidate) => candidate.is_primary()) ?? images[0];
  if (!image) throw new PhotoProblem('convert_failed');
  try {
    const width = image.get_width();
    const height = image.get_height();
    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext('2d');
    if (!context) throw new PhotoProblem('convert_failed');
    const pixels = context.createImageData(width, height);
    await new Promise<void>((resolve, reject) => {
      image.display(pixels, (shown) =>
        shown ? resolve() : reject(new PhotoProblem('convert_failed')),
      );
    });
    context.putImageData(pixels, 0, 0);
    return { source: canvas, width, height, close: () => (canvas.width = 0) };
  } finally {
    for (const each of images) each.free();
  }
}

/** Decodes a JPEG, PNG or WebP file, turned upright as its EXIF data says. */
async function decodeImage(file: Blob): Promise<Decoded> {
  const bitmap = await createImageBitmap(file, { imageOrientation: 'from-image' });
  return {
    source: bitmap,
    width: bitmap.width,
    height: bitmap.height,
    close: () => bitmap.close(),
  };
}

/**
 * The photo to send for `file`: the file itself, or a converted and
 * scaled-down copy. Throws a `PhotoProblem` if it cannot be sent.
 */
export async function preparePhoto(file: File): Promise<Blob> {
  const head = new Uint8Array(await file.slice(0, HEAD_BYTES).arrayBuffer());
  const kind = photoKind(file.name, file.type, head);
  const plan = photoPlan(kind, file.size);
  if (plan.action === 'refuse') throw new PhotoProblem(plan.reason);
  if (plan.action === 'send') {
    // Sent with its type, so the service and the address say SVG.
    return kind === 'svg' && file.type !== 'image/svg+xml'
      ? new Blob([file], { type: 'image/svg+xml' })
      : file;
  }

  let decoded: Decoded;
  try {
    decoded = kind === 'heic' ? await decodeHeic(file) : await decodeImage(file);
  } catch (reason) {
    if (reason instanceof PhotoProblem) throw reason;
    throw new PhotoProblem('convert_failed');
  }
  try {
    const { width, height } = fitWithin(decoded.width, decoded.height);
    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext('2d');
    if (!context) throw new PhotoProblem('convert_failed');
    context.imageSmoothingQuality = 'high';
    context.drawImage(decoded.source, 0, 0, width, height);
    const blob = await new Promise<Blob | null>((resolve) =>
      canvas.toBlob(resolve, plan.type, JPEG_QUALITY),
    );
    if (!blob) throw new PhotoProblem('convert_failed');
    return blob;
  } finally {
    decoded.close();
  }
}

/** The text key of why a photo was not prepared. */
export function photoProblemKey(
  reason: PhotoProblem['reason'],
): 'api_error.photo_too_large' | 'api_error.unsupported_photo' | 'roster.photo_convert_failed' {
  if (reason === 'too_large') return 'api_error.photo_too_large';
  if (reason === 'unsupported') return 'api_error.unsupported_photo';
  return 'roster.photo_convert_failed';
}
