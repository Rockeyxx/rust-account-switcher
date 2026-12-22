//! Account pictures in the sizes of the window, with rounded corners.

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

/// Where a picture comes from. The window draws it in the size it needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Picture {
    /// Shapes on a square, as SVG without a size.
    Drawn(&'static str),
}

/// The two places where the window shows a picture: side and corner radius in the mockup's pixels.
#[derive(Clone, Copy, Debug)]
pub enum Place {
    Row,
    Display,
}

impl Place {
    fn size(self) -> (f32, f32) {
        match self {
            Self::Row => (32.0, 5.0),
            Self::Display => (88.0, 6.0),
        }
    }
}

impl Picture {
    /// Draws the picture so that one of its pixels is one pixel of the screen.
    pub fn draw(&self, place: Place, scale: f32) -> Image {
        let (side, radius) = place.size();
        let side = (side * scale).round() as u32;
        let mut pixels = match self {
            Self::Drawn(shapes) => drawn(shapes, side),
        };
        round_corners(&mut pixels, radius * scale);
        Image::from_rgba8(pixels)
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
}
