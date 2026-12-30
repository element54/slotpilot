//! Driver and car photos: files in `<data dir>/photos/` (drivers) and
//! `<data dir>/photos/cars/` (cars), one per driver or car, named after
//! its id with the extension of the image type, e.g. `7.jpg`. Track
//! profile logos are the same kind of file beside the profile, in
//! `<data dir>/tracks/`, named `<profile id>.logo.<extension>`. The own
//! images of the slide show of idle race views are numbered files in
//! `<data dir>/photos/slides/`, so a backup of the photos holds them too.
//! The logo for printouts is one file of its own in the photo folder,
//! `<data dir>/photos/print-logo.<extension>`; driver photos are found by
//! their id, so nothing mistakes it for one.

use std::fmt;
use std::fs;
use std::io;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::atomic_file::write_atomic;
use crate::cars::CarId;
use crate::drivers::DriverId;
use crate::photo_image::prepare;
use crate::profile_dir::{TRACKS, is_safe_id};
use crate::svg::SvgError;
use crate::temporary_files::TemporaryFiles;

/// The largest photo accepted: 25 MiB, enough for a phone's camera. It is
/// stored scaled down (see [`crate::photo_image`]).
pub const MAX_PHOTO_BYTES: usize = 25 * 1024 * 1024;

/// The photo folder in the data folder.
pub const PHOTOS_FOLDER: &str = "photos";

/// The folder of the car photos in the photo folder.
pub const CAR_PHOTOS_FOLDER: &str = "cars";

/// The folder of the slide show's images in the photo folder.
pub const SLIDE_IMAGES_FOLDER: &str = "slides";

/// What a photo belongs to: a driver, a car or a track profile, by id.
pub trait PhotoOwner {
    /// The photo's file name without the extension.
    fn photo_key(&self) -> String;

    /// Whether `key` is the [`photo_key`](Self::photo_key) of some owner of
    /// this kind.
    fn is_photo_key(key: &str) -> bool;
}

/// Whether `key` is an id in the database, written as its number.
pub(crate) fn is_id(key: &str) -> bool {
    key.parse::<i64>().is_ok_and(|id| id.to_string() == key)
}

impl PhotoOwner for DriverId {
    fn photo_key(&self) -> String {
        self.0.to_string()
    }

    fn is_photo_key(key: &str) -> bool {
        is_id(key)
    }
}

impl PhotoOwner for CarId {
    fn photo_key(&self) -> String {
        self.0.to_string()
    }

    fn is_photo_key(key: &str) -> bool {
        is_id(key)
    }
}

/// A track profile as the owner of its logo, by the profile's id. Its
/// logo is `<id>.logo.<extension>` beside the profile's `<id>.json`, which
/// the profile loader, reading only `.json` files, leaves alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackLogo(String);

impl TrackLogo {
    /// The logo of the track profile `id`; `None` for an id that cannot
    /// be a profile's file name ([`is_safe_id`]).
    pub fn of(id: &str) -> Option<Self> {
        is_safe_id(id).then(|| TrackLogo(id.to_owned()))
    }
}

impl PhotoOwner for TrackLogo {
    fn photo_key(&self) -> String {
        format!("{}.logo", self.0)
    }

    fn is_photo_key(key: &str) -> bool {
        key.strip_suffix(".logo").is_some_and(is_safe_id)
    }
}

/// The logo for printouts as the owner of its file: one for the whole
/// installation, `print-logo.<extension>` in the photo folder (so a backup
/// of the photos holds it too).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrintLogo;

impl PhotoOwner for PrintLogo {
    fn photo_key(&self) -> String {
        "print-logo".to_owned()
    }

    fn is_photo_key(key: &str) -> bool {
        key == PrintLogo.photo_key()
    }
}

/// One of the slide show's own images (a club logo, a sponsor, dates), by
/// its number: 1 for the first ever added, each new one after the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SlideImageId(pub u32);

impl PhotoOwner for SlideImageId {
    fn photo_key(&self) -> String {
        self.0.to_string()
    }

    fn is_photo_key(key: &str) -> bool {
        is_id(key)
    }
}

/// The photos of drivers (or, as [`CarPhotos`], of cars) in a data folder.
#[derive(Debug, Clone)]
pub struct Photos<Id = DriverId> {
    folder: PathBuf,
    owner: PhantomData<fn(Id)>,
}

/// The car photos in a data folder.
pub type CarPhotos = Photos<CarId>;

/// The logos of the track profiles in a data folder.
pub type TrackLogos = Photos<TrackLogo>;

/// The slide show's own images in a data folder.
pub type SlideImages = Photos<SlideImageId>;

/// The logo for printouts in a data folder.
pub type PrintLogos = Photos<PrintLogo>;

/// The image types accepted for photos, told apart by their first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageType {
    Jpeg,
    Png,
    Webp,
    /// Kept as a drawing, written again with only harmless parts
    /// ([`crate::svg`]).
    Svg,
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
    /// Not a JPEG, PNG, WebP or SVG image.
    UnsupportedType,
    /// An SVG image that cannot be made safe.
    Svg(SvgError),
    /// Looks like one of those, but cannot be decoded.
    Unreadable,
    /// Larger than [`MAX_PHOTO_BYTES`].
    TooLarge,
    Io(io::Error),
}

impl ImageType {
    pub(crate) const ALL: [ImageType; 4] = [
        ImageType::Jpeg,
        ImageType::Png,
        ImageType::Webp,
        ImageType::Svg,
    ];

    /// The type of an image from its first bytes (an SVG from its text);
    /// `None` for anything other than JPEG, PNG, WebP and SVG.
    pub fn detect(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\xff\xd8\xff") {
            Some(ImageType::Jpeg)
        } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(ImageType::Png)
        } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
            Some(ImageType::Webp)
        } else if crate::svg::looks_like_svg(bytes) {
            Some(ImageType::Svg)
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
            ImageType::Svg => "image/svg+xml",
        }
    }

    /// The file extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            ImageType::Jpeg => "jpg",
            ImageType::Png => "png",
            ImageType::Webp => "webp",
            ImageType::Svg => "svg",
        }
    }
}

impl Photos<DriverId> {
    /// The driver photos in `<data_dir>/photos/`. The folder is created
    /// when the first photo is saved.
    pub fn new(data_dir: &Path) -> Self {
        Photos {
            folder: data_dir.join(PHOTOS_FOLDER),
            owner: PhantomData,
        }
    }

    /// The track profile logos in `<data_dir>/tracks/`, beside the
    /// profiles (so a backup of the profiles holds them too).
    pub fn track_logos(data_dir: &Path) -> TrackLogos {
        Photos {
            folder: data_dir.join(TRACKS),
            owner: PhantomData,
        }
    }

    /// The logo for printouts, `<data_dir>/photos/print-logo.<extension>`
    /// (so a backup of the photo folder holds it too). The folder is
    /// created when the logo is first saved.
    pub fn print_logo(data_dir: &Path) -> PrintLogos {
        Photos {
            folder: data_dir.join(PHOTOS_FOLDER),
            owner: PhantomData,
        }
    }

    /// The car photos, in the folder `cars/` of this one (so a backup of
    /// the photo folder holds them too).
    pub fn cars(&self) -> CarPhotos {
        Photos {
            folder: self.folder.join(CAR_PHOTOS_FOLDER),
            owner: PhantomData,
        }
    }

    /// The slide show's own images, in the folder `slides/` of this one
    /// (so a backup of the photo folder holds them too).
    pub fn slides(&self) -> SlideImages {
        Photos {
            folder: self.folder.join(SLIDE_IMAGES_FOLDER),
            owner: PhantomData,
        }
    }
}

impl Photos<SlideImageId> {
    /// The images there are, in the order they were added. Files of other
    /// names are left alone.
    pub fn list(&self) -> io::Result<Vec<SlideImageId>> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut ids = Vec::new();
        for entry in entries {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name();
            let Some((stem, extension)) = name.to_str().and_then(|name| name.split_once('.'))
            else {
                continue;
            };
            let known = ImageType::ALL
                .iter()
                .any(|image_type| image_type.extension() == extension);
            let number = stem
                .bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| stem.parse::<u32>().ok())
                .flatten();
            if let (true, Some(number)) = (known, number) {
                ids.push(SlideImageId(number));
            }
        }
        ids.sort();
        ids.dedup();
        Ok(ids)
    }

    /// Saves `bytes` as a new image, after the last one, as [`Photos::save`]
    /// saves a photo.
    pub fn add(&self, bytes: &[u8]) -> Result<SlideImageId, PhotoError> {
        let last = self.list()?.last().map_or(0, |id| id.0);
        let id = SlideImageId(last.checked_add(1).ok_or(PhotoError::TooLarge)?);
        self.save(id, bytes)?;
        Ok(id)
    }
}

impl<Id: PhotoOwner> Photos<Id> {
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Saves `bytes` as the photo of `driver` (or car), replacing an
    /// older photo of any type; large or turned photos are stored scaled
    /// down and upright, SVG images with only their harmless parts
    /// ([`prepare`]). The file is written in full before it replaces the
    /// old one, so a crash never leaves half a photo. Does not check that
    /// the driver exists.
    pub fn save(&self, driver: Id, bytes: &[u8]) -> Result<ImageType, PhotoError> {
        if bytes.len() > MAX_PHOTO_BYTES {
            return Err(PhotoError::TooLarge);
        }
        let (image_type, bytes) = prepare(bytes)?;
        self.write(&driver, image_type, &bytes)?;
        Ok(image_type)
    }

    /// Writes `bytes` as the photo of `owner`, which then has no photo of
    /// another type.
    fn write(&self, owner: &Id, image_type: ImageType, bytes: &[u8]) -> io::Result<()> {
        write_atomic(&self.path(owner, image_type), bytes)?;
        for other in ImageType::ALL.into_iter().filter(|&t| t != image_type) {
            remove_if_present(&self.path(owner, other))?;
        }
        Ok(())
    }

    /// Writes `photo` as stored (already prepared) as the photo of `owner`.
    pub fn put(&self, owner: Id, photo: &Photo) -> io::Result<()> {
        self.write(&owner, photo.image_type, &photo.bytes)
    }

    /// Removes the photos in the folder that were never written in full.
    pub(crate) fn remove_temporary(&self, files: &mut TemporaryFiles) {
        files.remove_in(&self.folder, &[], |name| {
            name.rsplit_once('.').is_some_and(|(key, extension)| {
                Id::is_photo_key(key) && ImageType::ALL.iter().any(|t| t.extension() == extension)
            })
        });
    }

    /// The photos in `folder`.
    pub(crate) fn in_folder(folder: PathBuf) -> Self {
        Photos {
            folder,
            owner: PhantomData,
        }
    }

    /// Gives `to` the photo of `from` as it is stored, or no photo if
    /// `from` has none.
    pub fn copy(&self, from: Id, to: Id) -> io::Result<()> {
        match self.read(from)? {
            Some(photo) => self.write(&to, photo.image_type, &photo.bytes),
            None => self.remove(to),
        }
    }

    /// Where the photo of `driver` is, if there is one.
    pub fn find(&self, driver: Id) -> io::Result<Option<PhotoFile>> {
        // Normally there is at most one file. After a crash during `save`
        // there may be two; the newer one is the photo.
        let mut newest: Option<(SystemTime, PhotoFile)> = None;
        for image_type in ImageType::ALL {
            let path = self.path(&driver, image_type);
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
    pub fn read(&self, driver: Id) -> io::Result<Option<Photo>> {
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
    pub fn remove(&self, driver: Id) -> io::Result<()> {
        for image_type in ImageType::ALL {
            remove_if_present(&self.path(&driver, image_type))?;
        }
        Ok(())
    }

    fn path(&self, driver: &Id, image_type: ImageType) -> PathBuf {
        self.folder
            .join(format!("{}.{}", driver.photo_key(), image_type.extension()))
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
            PhotoError::UnsupportedType => {
                write!(f, "a photo must be a JPEG, PNG, WebP or SVG image")
            }
            PhotoError::Svg(error) => write!(f, "{error}"),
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
            PhotoError::Svg(error) => Some(error),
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

    /// The files in the photo folder (not the folders in it).
    fn files(photos: &Photos) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(photos.folder())
            .unwrap()
            .map(|entry| entry.unwrap())
            .filter(|entry| entry.file_type().unwrap().is_file())
            .map(|entry| entry.file_name().into_string().unwrap())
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
        assert_eq!(
            ImageType::detect(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
            Some(ImageType::Svg)
        );
        assert_eq!(ImageType::detect(b"<html></html>"), None);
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

    const SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><script>alert(2)</script><circle r="4"/></svg>"#;

    #[test]
    fn svg_images_are_stored_as_svg_without_what_could_run() {
        let dir = tempfile::tempdir().unwrap();
        let photos = Photos::new(dir.path());
        photos.save(DriverId(1), &png()).unwrap();
        assert_eq!(photos.save(DriverId(1), SVG).unwrap(), ImageType::Svg);
        assert_eq!(files(&photos), ["1.svg"]);
        let photo = photos.read(DriverId(1)).unwrap().unwrap();
        assert_eq!(photo.image_type, ImageType::Svg);
        assert_eq!(
            String::from_utf8(photo.bytes).unwrap(),
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><circle r=\"4\"/></svg>\n"
        );
    }

    #[test]
    fn svg_images_that_cannot_be_made_safe_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let photos = Photos::new(dir.path());
        let result = photos.save(
            DriverId(1),
            b"<!DOCTYPE svg [<!ENTITY a \"b\">]><svg xmlns=\"http://www.w3.org/2000/svg\"/>",
        );
        assert!(
            matches!(result, Err(PhotoError::Svg(SvgError::Declarations))),
            "{result:?}"
        );
        assert_eq!(photos.find(DriverId(1)).unwrap(), None);
    }

    #[test]
    fn car_photos_are_kept_apart_from_driver_photos() {
        let dir = tempfile::tempdir().unwrap();
        let drivers = Photos::new(dir.path());
        let cars = drivers.cars();
        drivers.save(DriverId(1), &png()).unwrap();
        cars.save(CarId(1), &jpeg()).unwrap();
        assert_eq!(
            cars.find(CarId(1)).unwrap().unwrap().path,
            dir.path().join("photos").join("cars").join("1.jpg")
        );
        assert_eq!(drivers.read(DriverId(1)).unwrap().unwrap().bytes, png());
        cars.remove(CarId(1)).unwrap();
        assert_eq!(cars.find(CarId(1)).unwrap(), None);
        assert!(drivers.find(DriverId(1)).unwrap().is_some());
    }

    #[test]
    fn track_logos_lie_beside_the_profiles_named_after_them() {
        let dir = tempfile::tempdir().unwrap();
        let logos = Photos::track_logos(dir.path());
        let home = TrackLogo::of("home track").unwrap();
        assert_eq!(logos.save(home.clone(), &png()).unwrap(), ImageType::Png);
        assert_eq!(
            logos.find(home.clone()).unwrap().unwrap().path,
            dir.path().join("tracks").join("home track.logo.png")
        );
        logos.save(home.clone(), SVG).unwrap();
        assert_eq!(
            logos.find(home.clone()).unwrap().unwrap().path,
            dir.path().join("tracks").join("home track.logo.svg")
        );
        logos.remove(home.clone()).unwrap();
        assert_eq!(logos.find(home).unwrap(), None);
    }

    #[test]
    fn ids_that_cannot_be_file_names_have_no_logo() {
        for id in ["", "../x", "a/b", ".hidden", "CON"] {
            assert_eq!(TrackLogo::of(id), None, "{id}");
        }
    }

    #[test]
    fn a_copy_takes_the_photo_as_stored_or_none() {
        let dir = tempfile::tempdir().unwrap();
        let logos = Photos::track_logos(dir.path());
        let (a, b, c) = (
            TrackLogo::of("a").unwrap(),
            TrackLogo::of("b").unwrap(),
            TrackLogo::of("c").unwrap(),
        );
        logos.save(a.clone(), SVG).unwrap();
        logos.save(b.clone(), &png()).unwrap();
        logos.copy(a.clone(), b.clone()).unwrap();
        assert_eq!(
            logos.read(b.clone()).unwrap(),
            logos.read(a.clone()).unwrap()
        );
        assert_eq!(
            logos.find(b.clone()).unwrap().unwrap().image_type,
            ImageType::Svg
        );
        assert!(
            !dir.path().join("tracks/b.logo.png").exists(),
            "the older logo is gone"
        );
        logos.copy(c, b.clone()).unwrap();
        assert_eq!(logos.find(b).unwrap(), None);
        assert!(logos.find(a).unwrap().is_some());
    }

    #[test]
    fn slide_images_are_numbered_in_their_own_folder() {
        let dir = tempfile::tempdir().unwrap();
        let drivers = Photos::new(dir.path());
        let slides = drivers.slides();
        assert_eq!(slides.list().unwrap(), []);
        drivers.save(DriverId(1), &png()).unwrap();
        assert_eq!(slides.add(&png()).unwrap(), SlideImageId(1));
        assert_eq!(slides.add(SVG).unwrap(), SlideImageId(2));
        assert_eq!(slides.add(&jpeg()).unwrap(), SlideImageId(3));
        assert_eq!(
            slides.find(SlideImageId(2)).unwrap().unwrap().path,
            dir.path().join("photos").join("slides").join("2.svg")
        );
        slides.remove(SlideImageId(2)).unwrap();
        assert_eq!(slides.list().unwrap(), [SlideImageId(1), SlideImageId(3)]);
        // A new one comes after the last, never in a gap.
        assert_eq!(slides.add(&png()).unwrap(), SlideImageId(4));
        assert!(drivers.find(DriverId(1)).unwrap().is_some());
    }

    #[test]
    fn slide_images_list_only_their_own_files() {
        let dir = tempfile::tempdir().unwrap();
        let slides = Photos::new(dir.path()).slides();
        slides.add(&png()).unwrap();
        let folder = slides.folder().to_path_buf();
        fs::write(folder.join("notes.txt"), b"x").unwrap();
        fs::write(folder.join("x.png"), b"x").unwrap();
        fs::write(folder.join("7.gif"), b"x").unwrap();
        fs::create_dir(folder.join("9.png.d")).unwrap();
        assert_eq!(slides.list().unwrap(), [SlideImageId(1)]);
    }

    #[test]
    fn slide_images_are_checked_as_photos() {
        let dir = tempfile::tempdir().unwrap();
        let slides = Photos::new(dir.path()).slides();
        assert!(matches!(
            slides.add(b"GIF89a"),
            Err(PhotoError::UnsupportedType)
        ));
        assert_eq!(slides.list().unwrap(), []);
        slides.add(SVG).unwrap();
        let svg = slides.read(SlideImageId(1)).unwrap().unwrap();
        assert!(!String::from_utf8(svg.bytes).unwrap().contains("script"));
    }

    #[test]
    fn the_logo_for_printouts_is_one_file_in_the_photo_folder() {
        let dir = tempfile::tempdir().unwrap();
        let drivers = Photos::new(dir.path());
        let logo = Photos::print_logo(dir.path());
        assert_eq!(logo.find(PrintLogo).unwrap(), None);
        drivers.save(DriverId(1), &png()).unwrap();
        assert_eq!(logo.save(PrintLogo, &png()).unwrap(), ImageType::Png);
        assert_eq!(
            logo.find(PrintLogo).unwrap().unwrap().path,
            dir.path().join("photos").join("print-logo.png")
        );
        assert_eq!(logo.read(PrintLogo).unwrap().unwrap().bytes, png());
        // Another type replaces it.
        assert_eq!(logo.save(PrintLogo, &jpeg()).unwrap(), ImageType::Jpeg);
        assert_eq!(files(&drivers), ["1.png", "print-logo.jpg"]);
        // A drawing keeps only what draws.
        assert_eq!(logo.save(PrintLogo, SVG).unwrap(), ImageType::Svg);
        assert_eq!(files(&drivers), ["1.png", "print-logo.svg"]);
        assert!(
            !String::from_utf8(logo.read(PrintLogo).unwrap().unwrap().bytes)
                .unwrap()
                .contains("script")
        );
        logo.remove(PrintLogo).unwrap();
        assert_eq!(logo.find(PrintLogo).unwrap(), None);
        assert_eq!(files(&drivers), ["1.png"]);
        assert!(drivers.find(DriverId(1)).unwrap().is_some());
    }

    #[test]
    fn a_large_logo_for_printouts_is_stored_scaled_down() {
        let dir = tempfile::tempdir().unwrap();
        let logo = Photos::print_logo(dir.path());
        let big = image_bytes(3000, 1500, ImageFormat::Png);
        logo.save(PrintLogo, &big).unwrap();
        let stored = logo.read(PrintLogo).unwrap().unwrap();
        let image = image::load_from_memory(&stored.bytes).unwrap();
        assert_eq!((image.width(), image.height()), (1024, 512));
        assert!(matches!(
            logo.save(PrintLogo, b"GIF89a"),
            Err(PhotoError::UnsupportedType)
        ));
        assert!(logo.find(PrintLogo).unwrap().is_some(), "the old one stays");
    }

    #[test]
    fn removing_a_missing_photo_is_fine() {
        let dir = tempfile::tempdir().unwrap();
        let photos = Photos::new(dir.path());
        photos.remove(DriverId(1)).unwrap();
    }
}
