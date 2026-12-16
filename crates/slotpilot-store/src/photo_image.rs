//! Making an uploaded photo fit for the race views: phones take pictures
//! of many megapixels, often stored sideways with an EXIF note on how to
//! turn them, and with the place they were taken. A photo larger than
//! [`MAX_PHOTO_EDGE`], turned by EXIF or carrying EXIF data at all is
//! decoded, turned upright, scaled down and written again without the
//! EXIF data; any other photo is kept byte for byte. An SVG image is
//! kept as a drawing, written again with only its harmless parts.
//!
//! Guests send photos without a login, so a small file that claims a huge
//! picture must not take the memory of a Raspberry Pi: pictures beyond
//! [`MAX_DECODED_EDGE`] or [`MAX_DECODED_BYTES`] are refused before their
//! pixels are decoded, and photos are decoded one at a time.

use std::borrow::Cow;
use std::io::Cursor;
use std::sync::Mutex;

use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{ColorType, DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use slotpilot_core::LockExt;

use crate::photos::{ImageType, PhotoError};

/// The longest edge of a stored photo, in pixels. Race views show photos
/// small; even a big screen needs no more.
pub const MAX_PHOTO_EDGE: u32 = 1024;

/// The JPEG quality of a photo written again.
const JPEG_QUALITY: u8 = 85;

/// The longest edge of a picture that is decoded at all, in pixels: more
/// than any phone or camera takes (50 megapixels are some 8000 × 6000).
pub const MAX_DECODED_EDGE: u32 = 12_000;

/// The most memory a decoded picture may take, in bytes: enough for 50
/// megapixels with transparency (8160 × 6120 × 4 bytes, some 191 MiB),
/// a third of what a picture of the longest edges in colour would take.
pub const MAX_DECODED_BYTES: u64 = 192 * 1024 * 1024;

/// Held while a photo is decoded and written again, so that requests at
/// the same time (guests signing up, say) never hold several pictures in
/// memory at once.
static DECODING: Mutex<()> = Mutex::new(());

/// Whether a picture of `width` × `height` in `color` may be decoded.
fn fits(width: u32, height: u32, color: ColorType) -> bool {
    width <= MAX_DECODED_EDGE
        && height <= MAX_DECODED_EDGE
        && u64::from(width) * u64::from(height) * u64::from(color.bytes_per_pixel())
            <= MAX_DECODED_BYTES
}

/// The limits the decoders themselves keep to.
fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DECODED_EDGE);
    limits.max_image_height = Some(MAX_DECODED_EDGE);
    limits.max_alloc = Some(MAX_DECODED_BYTES);
    limits
}

/// The photo as it is stored: `bytes` unchanged, or written again as a
/// JPEG (or a PNG if it has transparency), or an SVG image made safe.
pub fn prepare(bytes: &[u8]) -> Result<(ImageType, Cow<'_, [u8]>), PhotoError> {
    let image_type = ImageType::detect(bytes).ok_or(PhotoError::UnsupportedType)?;
    let format = match image_type {
        ImageType::Jpeg => ImageFormat::Jpeg,
        ImageType::Png => ImageFormat::Png,
        ImageType::Webp => ImageFormat::WebP,
        // A drawing scales by itself; it only has to be made safe.
        ImageType::Svg => {
            let cleaned = crate::svg::sanitize(bytes).map_err(PhotoError::Svg)?;
            return Ok((ImageType::Svg, Cow::Owned(cleaned)));
        }
    };
    let _one_at_a_time = DECODING.lock_or_recover();
    let mut reader = ImageReader::new(Cursor::new(bytes));
    reader.set_format(format);
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(|_| PhotoError::Unreadable)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let has_exif = decoder
        .exif_metadata()
        .ok()
        .flatten()
        .is_some_and(|exif| !exif.is_empty());
    let (width, height) = decoder.dimensions();
    // Checked here too, since not every decoder keeps to its limits.
    if !fits(width, height, decoder.color_type()) {
        return Err(PhotoError::Unreadable);
    }
    let too_large = width.max(height) > MAX_PHOTO_EDGE;
    // Decoded in full even if kept, so a damaged file is never stored.
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| PhotoError::Unreadable)?;
    if !too_large && !has_exif && orientation == Orientation::NoTransforms {
        return Ok((image_type, Cow::Borrowed(bytes)));
    }
    if too_large {
        // Averages the pixels each new one covers: as good as finer
        // filters for shrinking, and fast enough for a Raspberry Pi.
        // Before turning, which then copies only the small picture; the
        // bounds are square, so the order changes nothing else.
        image = image.thumbnail(MAX_PHOTO_EDGE, MAX_PHOTO_EDGE);
    }
    image.apply_orientation(orientation);
    let mut out = Vec::new();
    if image.color().has_alpha() {
        image
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .map_err(|_| PhotoError::Unreadable)?;
        Ok((ImageType::Png, Cow::Owned(out)))
    } else {
        image
            .to_rgb8()
            .write_with_encoder(JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY))
            .map_err(|_| PhotoError::Unreadable)?;
        Ok((ImageType::Jpeg, Cow::Owned(out)))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use image::{GenericImageView, Rgb, RgbImage, Rgba, RgbaImage};

    use super::*;

    /// A real image of `width` × `height` in `format`: red on the left
    /// half, blue on the right.
    pub(crate) fn image_bytes(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let image = RgbImage::from_fn(width, height, |x, _| {
            if x < width / 2 {
                Rgb([255, 0, 0])
            } else {
                Rgb([0, 0, 255])
            }
        });
        let mut out = Vec::new();
        DynamicImage::ImageRgb8(image)
            .write_to(&mut Cursor::new(&mut out), format)
            .unwrap();
        out
    }

    /// `jpeg` with an EXIF segment saying how to turn it (`orientation`,
    /// 1–8) right after the start marker.
    fn with_exif_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8> {
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"MM\0\x2a\0\0\0\x08"); // big endian, IFD at 8
        tiff.extend_from_slice(&1u16.to_be_bytes()); // one entry
        tiff.extend_from_slice(&0x0112u16.to_be_bytes()); // Orientation
        tiff.extend_from_slice(&3u16.to_be_bytes()); // SHORT
        tiff.extend_from_slice(&1u32.to_be_bytes()); // one value
        tiff.extend_from_slice(&orientation.to_be_bytes());
        tiff.extend_from_slice(&[0, 0]); // padding of the value
        tiff.extend_from_slice(&0u32.to_be_bytes()); // no next IFD
        let mut segment = b"Exif\0\0".to_vec();
        segment.extend_from_slice(&tiff);
        let mut out = jpeg[..2].to_vec();
        out.extend_from_slice(&[0xff, 0xe1]);
        out.extend_from_slice(&((segment.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&segment);
        out.extend_from_slice(&jpeg[2..]);
        out
    }

    fn decode(bytes: &[u8]) -> DynamicImage {
        image::load_from_memory(bytes).unwrap()
    }

    #[test]
    fn small_photos_are_kept_as_they_are() {
        for (format, image_type) in [
            (ImageFormat::Jpeg, ImageType::Jpeg),
            (ImageFormat::Png, ImageType::Png),
            (ImageFormat::WebP, ImageType::Webp),
        ] {
            let bytes = image_bytes(MAX_PHOTO_EDGE, 600, format);
            let (stored_type, stored) = prepare(&bytes).unwrap();
            assert_eq!(stored_type, image_type);
            assert!(matches!(stored, Cow::Borrowed(_)), "{format:?}");
        }
    }

    #[test]
    fn large_photos_are_scaled_down_to_the_longest_edge() {
        for format in [ImageFormat::Jpeg, ImageFormat::Png, ImageFormat::WebP] {
            let bytes = image_bytes(1600, 800, format);
            let (stored_type, stored) = prepare(&bytes).unwrap();
            assert_eq!(stored_type, ImageType::Jpeg, "{format:?}");
            let image = decode(&stored);
            assert_eq!(image.dimensions(), (MAX_PHOTO_EDGE, 512), "{format:?}");
        }
        let bytes = image_bytes(500, 2000, ImageFormat::Png);
        let image = decode(&prepare(&bytes).unwrap().1);
        assert_eq!(image.dimensions(), (256, MAX_PHOTO_EDGE));
    }

    #[test]
    fn transparent_photos_stay_png_when_scaled() {
        let image = RgbaImage::from_pixel(2000, 1000, Rgba([0, 128, 0, 100]));
        let mut bytes = Vec::new();
        DynamicImage::ImageRgba8(image)
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        let (stored_type, stored) = prepare(&bytes).unwrap();
        assert_eq!(stored_type, ImageType::Png);
        let image = decode(&stored);
        assert_eq!(image.dimensions(), (MAX_PHOTO_EDGE, 512));
        assert!(image.color().has_alpha());
    }

    #[test]
    fn photos_are_turned_upright_as_their_exif_data_says() {
        // 40 × 20, red left and blue right; orientation 6 means "turn 90°
        // clockwise to view", so upright it is 20 × 40, red on top.
        let jpeg = with_exif_orientation(&image_bytes(40, 20, ImageFormat::Jpeg), 6);
        let (stored_type, stored) = prepare(&jpeg).unwrap();
        assert_eq!(stored_type, ImageType::Jpeg);
        let image = decode(&stored).to_rgb8();
        assert_eq!(image.dimensions(), (20, 40));
        let top = image.get_pixel(10, 5);
        let bottom = image.get_pixel(10, 35);
        assert!(top[0] > 200 && top[2] < 60, "{top:?}");
        assert!(bottom[2] > 200 && bottom[0] < 60, "{bottom:?}");
    }

    #[test]
    fn exif_data_is_removed() {
        // Upright, but with EXIF data (which might hold where it was taken).
        let jpeg = with_exif_orientation(&image_bytes(40, 20, ImageFormat::Jpeg), 1);
        let (_, stored) = prepare(&jpeg).unwrap();
        assert!(matches!(stored, Cow::Owned(_)));
        assert!(!stored.windows(6).any(|window| window == b"Exif\0\0"));
        assert_eq!(decode(&stored).dimensions(), (40, 20));
    }

    #[test]
    fn photos_beyond_the_decoding_limits_are_refused() {
        // Thin, so cheap to make, but wider or higher than any photo.
        for format in [ImageFormat::Jpeg, ImageFormat::Png, ImageFormat::WebP] {
            for (width, height) in [(MAX_DECODED_EDGE + 1, 8), (8, MAX_DECODED_EDGE + 1)] {
                let bytes = image_bytes(width, height, format);
                let result = prepare(&bytes).map(|(image_type, _)| image_type);
                assert!(
                    matches!(result, Err(PhotoError::Unreadable)),
                    "{format:?} {width}×{height}: {result:?}"
                );
            }
        }
        let bytes = image_bytes(MAX_DECODED_EDGE, 8, ImageFormat::Png);
        assert_eq!(decode(&prepare(&bytes).unwrap().1).width(), MAX_PHOTO_EDGE);
    }

    #[test]
    fn photos_of_phones_fit_the_decoding_limits_and_bombs_do_not() {
        // 50 megapixels, as phones take them, also with transparency.
        assert!(fits(8160, 6120, ColorType::Rgb8));
        assert!(fits(8160, 6120, ColorType::Rgba8));
        assert!(fits(6120, 8160, ColorType::Rgb8));
        // A few hundred kilobytes of PNG that would take gigabytes.
        assert!(!fits(MAX_DECODED_EDGE, MAX_DECODED_EDGE, ColorType::Rgb8));
        assert!(!fits(10_000, 10_000, ColorType::Rgba16));
        assert!(!fits(MAX_DECODED_EDGE + 1, 1, ColorType::L8));
    }

    #[test]
    fn damaged_and_other_files_are_refused() {
        assert!(matches!(
            prepare(b"GIF89a"),
            Err(PhotoError::UnsupportedType)
        ));
        // Cut off in the middle of the pixels (a JPEG cut there still
        // shows its upper part, as in browsers) or before them.
        for (format, keep) in [
            (ImageFormat::Png, 2),
            (ImageFormat::WebP, 2),
            (ImageFormat::Jpeg, 10),
        ] {
            let mut damaged = image_bytes(300, 200, format);
            damaged.truncate(damaged.len() / keep);
            let result = prepare(&damaged).map(|(image_type, _)| image_type);
            assert!(
                matches!(result, Err(PhotoError::Unreadable)),
                "{format:?}: {result:?}"
            );
        }
        assert!(matches!(
            prepare(b"\x89PNG\r\n\x1a\n0000"),
            Err(PhotoError::Unreadable)
        ));
    }
}
