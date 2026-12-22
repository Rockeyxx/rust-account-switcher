//! Account pictures in the sizes of the window, with rounded corners.

use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

use image::imageops::FilterType;
use raswitcher_core::{error::Result, picture};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

/// Where a picture comes from. The window draws it in the size it needs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Picture {
    /// Shapes on a square, as SVG without a size.
    Drawn(&'static str),
    File(Arc<Photo>),
}

/// A picture from a file. Two of them are the same if their files are. It stays packed, because the
/// window needs only the small ones that it has drawn.
#[derive(Debug)]
pub struct Photo {
    file: u64,
    png: Vec<u8>,
}

impl PartialEq for Photo {
    fn eq(&self, other: &Self) -> bool {
        self.file == other.file
    }
}

impl Eq for Photo {}

impl Hash for Photo {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.file.hash(state);
    }
}

/// The places where the window shows a picture: side and corner radius in the mockup's pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// On the line of the warning in the settings.
    Pin,
    Row,
    Display,
}

impl Place {
    fn size(self) -> (f32, f32) {
        match self {
            Self::Pin => (22.0, 4.0),
            Self::Row => (32.0, 5.0),
            Self::Display => (88.0, 6.0),
        }
    }
}

impl Picture {
    /// Reads a file that the user has chosen.
    pub fn from_file(file: &[u8]) -> Result<Self> {
        let square = picture::from_bytes(file)?;
        let mut hasher = DefaultHasher::new();
        square.hash(&mut hasher);
        Ok(Self::File(Arc::new(Photo {
            file: hasher.finish(),
            png: square,
        })))
    }

    /// The file for the app's own folder. A drawn picture has none.
    pub fn png(&self) -> Option<&[u8]> {
        match self {
            Self::Drawn(_) => None,
            Self::File(photo) => Some(&photo.png),
        }
    }

    /// The whole picture as a square, without round corners.
    pub fn plain(&self, side: u32) -> SharedPixelBuffer<Rgba8Pixel> {
        match self {
            Self::Drawn(shapes) => drawn(shapes, side),
            Self::File(photo) => {
                // `from_file` has written this picture itself, so it can be read.
                let whole = image::load_from_memory(&photo.png).unwrap_or_default();
                let small =
                    image::imageops::resize(&whole.into_rgba8(), side, side, FilterType::Lanczos3);
                SharedPixelBuffer::clone_from_slice(&small, side, side)
            }
        }
    }

    /// Draws the picture so that one of its pixels is one pixel of the screen.
    pub fn draw(&self, place: Place, scale: f32) -> Image {
        let (side, radius) = place.size();
        let side = (side * scale).round() as u32;
        let mut pixels = self.plain(side);
        round_corners(&mut pixels, radius * scale);
        Image::from_rgba8(pixels)
    }
}

/// The pictures that the window has drawn already.
#[derive(Default)]
pub struct Gallery(RefCell<HashMap<(Picture, Place, u32), Image>>);

impl Gallery {
    pub fn draw(&self, picture: &Picture, place: Place, scale: f32) -> Image {
        let mut drawn = self.0.borrow_mut();
        let scale_key = scale.to_bits();
        // The window has moved to a screen with another scale.
        drawn.retain(|(_, _, other), _| *other == scale_key);
        drawn
            .entry((picture.clone(), place, scale_key))
            .or_insert_with(|| picture.draw(place, scale))
            .clone()
    }
}

fn drawn(shapes: &str, side: u32) -> SharedPixelBuffer<Rgba8Pixel> {
    let sized = shapes.replacen(
        "<svg ",
        &format!("<svg width=\"{side}\" height=\"{side}\" "),
        1,
    );
    Image::load_from_svg_data(sized.as_bytes())
        .ok()
        .and_then(|image| image.to_rgba8())
        .unwrap_or_else(|| SharedPixelBuffer::new(side, side))
}

fn round_corners(pixels: &mut SharedPixelBuffer<Rgba8Pixel>, radius: f32) {
    let side = pixels.width();
    let far = side as f32 - radius;
    for (i, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        let i = i as u32;
        let (x, y) = ((i % side) as f32 + 0.5, (i / side) as f32 + 0.5);
        let (dx, dy) = (
            (radius - x).max(x - far).max(0.0),
            (radius - y).max(y - far).max(0.0),
        );
        let covered = (radius + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0);
        pixel.a = (f32::from(pixel.a) * covered) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;
    use std::io::Cursor;

    const RED: Picture = Picture::Drawn(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><rect width="96" height="96" fill="#f00"/></svg>"##,
    );

    #[test]
    fn a_picture_fits_the_screen_and_has_round_corners() {
        for (scale, side) in [(1.0, 32), (1.5, 48), (2.0, 64)] {
            let pixels = RED.draw(Place::Row, scale).to_rgba8().unwrap();
            assert_eq!((pixels.width(), pixels.height()), (side, side));
            let at = |x: u32, y: u32| pixels.as_slice()[(y * side + x) as usize];
            assert_eq!(at(0, 0).a, 0);
            assert_eq!(at(side - 1, side - 1).a, 0);
            assert_eq!(
                at(side / 2, 0),
                Rgba8Pixel {
                    r: 255,
                    g: 0,
                    b: 0,
                    a: 255
                }
            );
        }
    }

    #[test]
    fn a_file_is_drawn_in_the_size_of_its_place() {
        let mut file = Cursor::new(vec![]);
        RgbaImage::from_pixel(300, 100, image::Rgba([0, 0, 255, 255]))
            .write_to(&mut file, image::ImageFormat::Png)
            .unwrap();
        let picture = Picture::from_file(file.get_ref()).unwrap();
        assert_eq!(picture, Picture::from_file(file.get_ref()).unwrap());
        for (place, side) in [(Place::Row, 48), (Place::Display, 132)] {
            let pixels = picture.draw(place, 1.5).to_rgba8().unwrap();
            assert_eq!((pixels.width(), pixels.height()), (side, side));
            let middle = pixels.as_slice()[(side / 2 * side + side / 2) as usize];
            assert_eq!((middle.r, middle.b, middle.a), (0, 255, 255));
        }
    }
}
