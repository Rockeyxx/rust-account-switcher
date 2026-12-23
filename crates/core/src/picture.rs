//! The pictures of the accounts, and what turns a picture into the one that the app keeps: a square
//! PNG with 256 pixels per side.

use std::fs::File;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};

use crate::error::{Error, Problem, Result};
use crate::fsutil;
use crate::paths::windows_file_name;

pub const SIDE: u32 = 256;
pub const MAX_BYTES: u64 = 20 << 20;
/// A job waits no longer for the picture of its account.
const MAX_WAIT: Duration = Duration::from_secs(1);

type Convert = fn(&Path) -> Result<Vec<u8>>;

/// The folder with the pictures of all accounts.
#[derive(Debug, Clone)]
pub struct Pictures {
    folder: PathBuf,
    convert: Convert,
    max_wait: Duration,
}

impl Pictures {
    /// `app` is the folder of the app.
    pub fn new(app: &Path) -> Self {
        Self::converted_by(app, from_file)
    }

    /// With something else in the place of [`from_file`], for the tests.
    pub fn converted_by(app: &Path, convert: Convert) -> Self {
        Self {
            folder: app.join("Pictures"),
            convert,
            max_wait: MAX_WAIT,
        }
    }

    /// With another limit than [`MAX_WAIT`], for tests on a busy PC.
    pub fn waiting_at_most(self, max_wait: Duration) -> Self {
        Self { max_wait, ..self }
    }

    /// Where the picture of an account is: the user's own, or a copy of the launcher's.
    pub fn place(&self, launcher: &str, file: &str, own: bool) -> PathBuf {
        let end = if own { "user.png" } else { "png" };
        self.folder
            .join(windows_file_name(launcher, None))
            .join(format!("{file}.{end}"))
    }

    /// Keeps a copy of a picture that the launcher has on this PC. It is read on a thread of its
    /// own, so a crash or a slow drive costs the job at most [`MAX_WAIT`].
    pub fn copy(&self, launcher: &str, file: &str, from: &Path) -> Result<()> {
        let (convert, from) = (self.convert, from.to_owned());
        let (sender, receiver) = mpsc::channel();
        thread::Builder::new()
            .spawn(move || sender.send(convert(&from)))
            .map_err(Error::system(|| "read a picture"))?;
        let png = receiver
            .recv_timeout(self.max_wait)
            .unwrap_or_else(|_| Err(Error::unexpected("the picture was not read")))?;
        fsutil::write_now(&self.place(launcher, file, false), &png)
    }
}

/// Reads a PNG, JPEG, WebP, GIF or BMP file. Fails with `PictureUnusable` if it is damaged, of
/// another kind or larger than 20 MB.
pub fn from_file(path: &Path) -> Result<Vec<u8>> {
    let tried = || "read a picture";
    let file = File::open(path).map_err(Error::system(tried))?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(Error::system(tried))?;
    from_bytes(&bytes)
}

pub fn from_bytes(bytes: &[u8]) -> Result<Vec<u8>> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Problem::PictureUnusable.into());
    }
    square(bytes).map_err(|_| Problem::PictureUnusable.into())
}

fn square(bytes: &[u8]) -> image::ImageResult<Vec<u8>> {
    let mut decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()?
        .into_decoder()?;
    // A photo from a phone lies on its side and says so.
    let orientation = decoder.orientation()?;
    // Refuses pictures that need more than 512 MB of RAM. `into_decoder` does not check this.
    Limits::default().reserve(decoder.total_bytes())?;
    let mut picture = DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(orientation);

    // The middle of the picture, without its longer ends.
    let side = picture.width().min(picture.height());
    let (x, y) = ((picture.width() - side) / 2, (picture.height() - side) / 2);
    let small = picture
        .crop_imm(x, y, side, side)
        .resize_exact(SIDE, SIDE, FilterType::CatmullRom);
    let mut png = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(small.into_rgba8()).write_to(&mut png, ImageFormat::Png)?;
    Ok(png.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageError, Rgb, RgbImage, RgbaImage};
    use std::time::Instant;

    const RED: Rgb<u8> = Rgb([250, 0, 0]);
    const BLUE: Rgb<u8> = Rgb([0, 0, 250]);

    fn written(picture: impl Into<DynamicImage>, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        picture.into().write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    }

    fn read(png: &[u8]) -> RgbaImage {
        assert_eq!(image::guess_format(png).unwrap(), ImageFormat::Png);
        let picture = image::load_from_memory(png).unwrap().into_rgba8();
        assert_eq!(picture.dimensions(), (SIDE, SIDE));
        picture
    }

    fn unusable(result: Result<Vec<u8>>) -> bool {
        matches!(result, Err(Error::Problem(Problem::PictureUnusable)))
    }

    #[test]
    fn every_kind_becomes_a_square_png() {
        for format in [
            ImageFormat::Png,
            ImageFormat::Jpeg,
            ImageFormat::WebP,
            ImageFormat::Gif,
            ImageFormat::Bmp,
        ] {
            let red = DynamicImage::from(RgbImage::from_pixel(40, 30, RED));
            // GIF is written with transparency only, and JPEG only without.
            let bytes = match format {
                ImageFormat::Jpeg => written(red, format),
                _ => written(red.into_rgba8(), format),
            };
            let pixel = read(&from_bytes(&bytes).unwrap()).get_pixel(128, 128).0;
            assert!(
                pixel[0] > 240 && pixel[1] < 10 && pixel[2] < 10,
                "{format:?} {pixel:?}"
            );
        }
    }

    #[test]
    fn the_middle_stays_and_the_longer_ends_go() {
        for (width, height) in [(600, 200), (200, 600)] {
            let middle = |x: u32, y: u32| {
                let along = if width > height { x } else { y };
                (200..400).contains(&along)
            };
            let picture =
                RgbImage::from_fn(width, height, |x, y| if middle(x, y) { RED } else { BLUE });
            let square = read(&from_bytes(&written(picture, ImageFormat::Png)).unwrap());
            for corner in [(4, 4), (251, 4), (4, 251), (251, 251)] {
                assert_eq!(square.get_pixel(corner.0, corner.1).0[0], 250);
            }
        }
    }

    #[test]
    fn a_picture_can_be_smaller_than_the_result_and_transparent() {
        let clear = RgbaImage::new(1, 7);
        let square = read(&from_bytes(&written(clear, ImageFormat::Png)).unwrap());
        assert_eq!(square.get_pixel(0, 0).0[3], 0);
    }

    #[test]
    fn a_photo_that_lies_on_its_side_is_turned() {
        // The left half is red. Orientation 6 means that it has to be turned to the right, so red
        // comes to the top.
        let photo = RgbImage::from_fn(64, 64, |x, _| if x < 32 { RED } else { BLUE });
        let jpeg = written(photo, ImageFormat::Jpeg);
        let exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let mut turned = jpeg[..2].to_vec();
        turned.extend([0xff, 0xe1, 0, exif.len() as u8 + 2]);
        turned.extend(exif);
        turned.extend(&jpeg[2..]);
        let square = read(&from_bytes(&turned).unwrap());
        assert!(square.get_pixel(128, 20).0[0] > 200);
        assert!(square.get_pixel(128, 235).0[2] > 200);
    }

    #[test]
    fn what_is_no_picture_or_too_large_cannot_be_used() {
        let folder = tempfile::tempdir().unwrap();
        let good = written(RgbImage::from_pixel(64, 64, RED), ImageFormat::Png);
        assert!(unusable(from_bytes(b"")));
        assert!(unusable(from_bytes(b"<svg></svg>")));
        assert!(unusable(from_bytes(&good[..good.len() / 2])));

        let path = folder.path().join("large.bmp");
        let mut large = written(RgbImage::from_pixel(4, 4, RED), ImageFormat::Bmp);
        std::fs::write(&path, &large).unwrap();
        assert!(from_file(&path).is_ok());
        large.resize(MAX_BYTES as usize + 1, 0);
        std::fs::write(&path, large).unwrap();
        assert!(unusable(from_file(&path)));
        assert_eq!(
            from_file(&folder.path().join("missing.png"))
                .unwrap_err()
                .cause(),
            Some(crate::error::Cause::NotFound)
        );
    }

    #[test]
    fn a_small_file_cannot_ask_for_all_the_memory() {
        // The header of a BMP with 60,000 by 60,000 pixels.
        let mut bmp = written(RgbImage::from_pixel(4, 4, RED), ImageFormat::Bmp);
        bmp[18..22].copy_from_slice(&60_000_u32.to_le_bytes());
        bmp[22..26].copy_from_slice(&60_000_u32.to_le_bytes());
        assert!(unusable(from_bytes(&bmp)));
        // The reason counts. Linux also promises memory that it does not have, and then the picture
        // is only refused because the file ends too early.
        assert!(matches!(square(&bmp), Err(ImageError::Limits(_))));
    }

    #[test]
    fn a_copy_is_there_soon_or_not_at_all() {
        let app = tempfile::tempdir().unwrap();
        let from = Path::new("picture");
        let copied = |convert: Convert| {
            let pictures = Pictures::converted_by(app.path(), convert);
            let copied = pictures.copy("GOG Galaxy", "1", from).is_ok();
            let place = pictures.place("GOG Galaxy", "1", false);
            (copied, std::fs::read(place).unwrap_or_default())
        };
        assert_eq!(copied(|_| panic!("a crash")), (false, vec![]));
        assert_eq!(copied(|_| Ok(vec![1])), (true, vec![1]));
        // The copy from before stays.
        assert_eq!(copied(|_| panic!("a crash")), (false, vec![1]));
        let begin = Instant::now();
        let slow = copied(|_| {
            thread::sleep(MAX_WAIT * 5);
            Ok(vec![2])
        });
        assert_eq!(slow, (false, vec![1]));
        assert!(begin.elapsed() < MAX_WAIT * 4);
    }

    #[cfg(windows)]
    #[test]
    fn a_copy_does_not_wait_for_another_program() {
        use std::os::windows::fs::OpenOptionsExt;
        let app = tempfile::tempdir().unwrap();
        let pictures = Pictures::converted_by(app.path(), |_| Ok(vec![1]));
        let copy = || pictures.copy("GOG Galaxy", "1", Path::new("picture"));
        copy().unwrap();
        let place = pictures.place("GOG Galaxy", "1", false);
        let open = File::options().read(true).share_mode(0).open(place);
        let begin = Instant::now();
        assert!(copy().is_err());
        assert!(begin.elapsed() < MAX_WAIT * 2);
        drop(open.unwrap());
        copy().unwrap();
    }
}
