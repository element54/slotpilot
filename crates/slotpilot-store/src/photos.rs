//! Driver photos: files in `<data dir>/photos/`, one per driver, named
//! after the driver id with the extension of the image type, e.g. `7.jpg`.

use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::drivers::DriverId;
use crate::photo_image::prepare;

/// The largest photo accepted: 25 MiB, enough for a phone's camera. It is
/// stored scaled down (see [`crate::photo_image`]).
pub const MAX_PHOTO_BYTES: usize = 25 * 1024 * 1024;

/// The photo folder in the data folder.
pub const PHOTOS_FOLDER: &str = "photos";

/// The driver photos in a data folder.
#[derive(Debug, Clone)]
pub struct Photos {
    folder: PathBuf,
}

/// The image types accepted for photos, told apart by their first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageType {
    Jpeg,
    Png,
    Webp,
}

/// A photo read back, with its type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Photo {
    pub image_type: ImageType,
    pub bytes: Vec<u8>,
}

/// Where a saved photo is, for serving the file directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoFile {
    pub image_type: ImageType,
    pub path: PathBuf,
}

/// Why a photo was not saved.
#[derive(Debug)]
pub enum PhotoError {
    /// Not a JPEG, PNG or WebP image.
    UnsupportedType,
    /// Looks like one of those, but cannot be decoded.
    Unreadable,
    /// Larger than [`MAX_PHOTO_BYTES`].
    TooLarge,
    Io(io::Error),
}

impl ImageType {
    const ALL: [ImageType; 3] = [ImageType::Jpeg, ImageType::Png, ImageType::Webp];

    /// The type of an image from its first bytes; `None` for anything
    /// other than JPEG, PNG and WebP.
    pub fn detect(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\xff\xd8\xff") {
            Some(ImageType::Jpeg)
        } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(ImageType::Png)
        } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
            Some(ImageType::Webp)
        } else {
            None
        }
    }

    /// The MIME type, for the `Content-Type` header.
    pub fn content_type(self) -> &'static str {
        match self {
            ImageType::Jpeg => "image/jpeg",
            ImageType::Png => "image/png",
            ImageType::Webp => "image/webp",
        }
    }

    /// The file extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            ImageType::Jpeg => "jpg",
            ImageType::Png => "png",
            ImageType::Webp => "webp",
        }
    }
}

impl Photos {
    /// The photos in `<data_dir>/photos/`. The folder is created when the
    /// first photo is saved.
    pub fn new(data_dir: &Path) -> Self {
        Photos {
            folder: data_dir.join(PHOTOS_FOLDER),
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Saves `bytes` as the photo of `driver`, replacing an older photo of
    /// any type; large or turned photos are stored scaled down and upright
    /// ([`prepare`]). The file is written in full before it replaces the
    /// old one, so a crash never leaves half a photo. Does not check that
    /// the driver exists.
    pub fn save(&self, driver: DriverId, bytes: &[u8]) -> Result<ImageType, PhotoError> {
        if bytes.len() > MAX_PHOTO_BYTES {
            return Err(PhotoError::TooLarge);
        }
        let (image_type, bytes) = prepare(bytes)?;
        fs::create_dir_all(&self.folder)?;
        let mut temp = tempfile::Builder::new()
            .prefix(".photo-")
            .tempfile_in(&self.folder)?;
        temp.write_all(&bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(self.path(driver, image_type))
            .map_err(|error| error.error)?;
        for other in ImageType::ALL.into_iter().filter(|&t| t != image_type) {
            remove_if_present(&self.path(driver, other))?;
        }
        Ok(image_type)
    }

    /// Where the photo of `driver` is, if there is one.
    pub fn find(&self, driver: DriverId) -> io::Result<Option<PhotoFile>> {
        // Normally there is at most one file. After a crash during `save`
        // there may be two; the newer one is the photo.
        let mut newest: Option<(SystemTime, PhotoFile)> = None;
        for image_type in ImageType::ALL {
            let path = self.path(driver, image_type);
            let modified = match fs::metadata(&path) {
                Ok(metadata) => metadata.modified()?,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            if newest.as_ref().is_none_or(|(time, _)| modified > *time) {
                newest = Some((modified, PhotoFile { image_type, path }));
            }
        }
        Ok(newest.map(|(_, file)| file))
    }

    /// The photo of `driver`, if there is one.
    pub fn read(&self, driver: DriverId) -> io::Result<Option<Photo>> {
        let Some(file) = self.find(driver)? else {
            return Ok(None);
        };
        match fs::read(&file.path) {
            Ok(bytes) => Ok(Some(Photo {
                image_type: file.image_type,
                bytes,
            })),
            // Removed since `find`.
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Deletes the photo of `driver`. No photo is not an error.
    pub fn remove(&self, driver: DriverId) -> io::Result<()> {
        for image_type in ImageType::ALL {
            remove_if_present(&self.path(driver, image_type))?;
        }
        Ok(())
    }

    fn path(&self, driver: DriverId, image_type: ImageType) -> PathBuf {
        self.folder
            .join(format!("{}.{}", driver.0, image_type.extension()))
    }
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

impl fmt::Display for PhotoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PhotoError::UnsupportedType => write!(f, "a photo must be a JPEG, PNG or WebP image"),
            PhotoError::Unreadable => {
                write!(f, "the photo cannot be read; the file may be damaged")
            }
            PhotoError::TooLarge => write!(
                f,
                "a photo must not be larger than {} MiB",
                MAX_PHOTO_BYTES / 1024 / 1024
            ),
            PhotoError::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for PhotoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PhotoError::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for PhotoError {
    fn from(error: io::Error) -> Self {
        PhotoError::Io(error)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use image::ImageFormat;

    use super::*;
    use crate::photo_image::tests::image_bytes;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF\0";
    const WEBP: &[u8] = b"RIFF\x24\0\0\0WEBPVP8 ";

    /// Small real images, kept as they are when saved.
    pub(crate) fn png() -> Vec<u8> {
        image_bytes(8, 6, ImageFormat::Png)
    }

    fn jpeg() -> Vec<u8> {
        image_bytes(8, 6, ImageFormat::Jpeg)
    }

    fn webp() -> Vec<u8> {
        image_bytes(8, 6, ImageFormat::WebP)
    }

    fn files(photos: &Photos) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(photos.folder())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn image_types_are_detected_from_their_first_bytes() {
        assert_eq!(ImageType::detect(JPEG), Some(ImageType::Jpeg));
        assert_eq!(ImageType::detect(PNG), Some(ImageType::Png));
        assert_eq!(ImageType::detect(WEBP), Some(ImageType::Webp));
        // A RIFF file that is not WebP, e.g. a WAV file.
        assert_eq!(ImageType::detect(b"RIFF\x24\0\0\0WAVEfmt "), None);
        assert_eq!(ImageType::detect(b"GIF89a"), None);
        assert_eq!(ImageType::detect(b"<svg xmlns="), None);
        assert_eq!(ImageType::detect(b"\x89PN"), None);
        assert_eq!(ImageType::detect(b""), None);
    }

    #[test]
    fn a_saved_photo_can_be_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let photos = Photos::new(dir.path());
        assert_eq!(photos.save(DriverId(3), &jpeg()).unwrap(), ImageType::Jpeg);
        assert_eq!(
            photos.read(DriverId(3)).unwrap(),
            Some(Photo {
                image_type: ImageType::Jpeg,
                bytes: jpeg(),
            })
        );
        assert_eq!(
            photos.find(DriverId(3)).unwrap(),
            Some(PhotoFile {
                image_type: ImageType::Jpeg,
                path: dir.path().join("photos").join("3.jpg"),
            })
        );
        assert_eq!(files(&photos), ["3.jpg"]);
    }

    #[test]
    fn a_driver_without_a_photo_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let photos = Photos::new(dir.path());
        assert_eq!(photos.find(DriverId(1)).unwrap(), None);
        assert_eq!(photos.read(DriverId(1)).unwrap(), None);
    }

    #[test]
    fn a_new_photo_replaces_one_of_another_type() {
        let dir = tempfile::tempdir().unwrap();
        let photos = Photos::new(dir.path());
        photos.save(DriverId(1), &jpeg()).unwrap();
        photos.save(DriverId(1), &webp()).unwrap();
        assert_eq!(files(&photos), ["1.webp"]);
        let photo = photos.read(DriverId(1)).unwrap().unwrap();
        assert_eq!(photo.image_type, ImageType::Webp);
        assert_eq!(photo.bytes, webp());
    }

    #[test]
    fn a_new_photo_replaces_one_of_the_same_type() {
        let dir = tempfile::tempdir().unwrap();
        let photos = Photos::new(dir.path());
        photos.save(DriverId(1), &png()).unwrap();
        let newer = image_bytes(9, 9, ImageFormat::Png);
        photos.save(DriverId(1), &newer).unwrap();
        assert_eq!(files(&photos), ["1.png"]);
        assert_eq!(photos.read(DriverId(1)).unwrap().unwrap().bytes, newer);
    }

    #[test]
    fn large_photos_are_stored_scaled_down() {
        let dir = tempfile::tempdir().unwrap();
        let photos = Photos::new(dir.path());
        let big = image_bytes(2048, 1536, ImageFormat::Png);
        assert_eq!(photos.save(DriverId(1), &big).unwrap(), ImageType::Jpeg);
        assert_eq!(files(&photos), ["1.jpg"]);
        let photo = photos.read(DriverId(1)).unwrap().unwrap();
        let image = image::load_from_memory(&photo.bytes).unwrap();
        assert_eq!((image.width(), image.height()), (1024, 768));
    }

    #[test]
    fn other_files_are_rejected_and_nothing_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let photos = Photos::new(dir.path());
        photos.save(DriverId(1), &png()).unwrap();
        let result = photos.save(DriverId(1), b"GIF89a");
        assert!(
            matches!(result, Err(PhotoError::UnsupportedType)),
            "{result:?}"
        );
        assert_eq!(files(&photos), ["1.png"]);
    }

    #[test]
    fn photos_over_25_mib_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let photos = Photos::new(dir.path());
        // Data after the end of a PNG is ignored by decoders.
        let mut bytes = png();
        bytes.resize(MAX_PHOTO_BYTES, 0);
        photos.save(DriverId(1), &bytes).unwrap();
        bytes.push(0);
        let result = photos.save(DriverId(2), &bytes);
        assert!(matches!(result, Err(PhotoError::TooLarge)), "{result:?}");
        assert_eq!(photos.find(DriverId(2)).unwrap(), None);
    }

    #[test]
    fn removing_deletes_only_that_drivers_photo() {
        let dir = tempfile::tempdir().unwrap();
        let photos = Photos::new(dir.path());
        photos.save(DriverId(1), &png()).unwrap();
        photos.save(DriverId(11), &png()).unwrap();
        photos.remove(DriverId(1)).unwrap();
        assert_eq!(files(&photos), ["11.png"]);
    }

    #[test]
    fn removing_a_missing_photo_is_fine() {
        let dir = tempfile::tempdir().unwrap();
        let photos = Photos::new(dir.path());
        photos.remove(DriverId(1)).unwrap();
    }
}
