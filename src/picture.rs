//! The pictures of an account: its photo and the logo of its site. Small copies are kept with
//! the app's data.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, ImageResult, Rgba, RgbaImage,
    imageops::FilterType,
};
use slint::{Rgba8Pixel, SharedPixelBuffer};

/// File types the user can choose.
pub const EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "ico"];
/// Sides in pixels: enough for the largest place each is shown on a high-density screen.
const SIZE: u32 = 160;
const LOGO_SIZE: u32 = 48;
/// The shortest side of a photo while it is being cropped: enough for the closest zoom.
const ORIGINAL_SIZE: u32 = 960;

#[derive(Clone, Copy)]
pub enum Kind {
    Photo,
    /// The logo the site has.
    SiteLogo,
    /// The logo the user chose instead.
    OwnLogo,
}

/// The part of a photo to keep.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crop {
    /// The center, as a fraction of the width and of the height.
    pub x: f32,
    pub y: f32,
    /// How many times the part fits in the shortest side.
    pub zoom: f32,
}

/// A whole photo, before cropping it.
pub struct Original(DynamicImage);

impl Original {
    /// Reads any supported picture.
    pub fn open(path: &Path) -> ImageResult<Self> {
        let picture = open(path)?;
        let excess = picture.width().min(picture.height()) as f32 / ORIGINAL_SIZE as f32;
        if excess <= 1.0 {
            return Ok(Self(picture));
        }
        let side = |length: u32| (length as f32 / excess).round() as u32;
        let (width, height) = (side(picture.width()), side(picture.height()));
        Ok(Self(picture.resize_exact(width, height, FilterType::Triangle)))
    }

    /// The photo for the screen, no wider than this, in pixels.
    pub fn shown_at(&self, width: u32) -> slint::Image {
        if width >= self.0.width() {
            return to_slint(&self.0.to_rgba8());
        }
        // Only the width limits it.
        to_slint(&self.0.resize(width.max(1), u32::MAX, FilterType::Triangle).into_rgba8())
    }

    /// Cuts a circle.
    pub fn crop(&self, Crop { x, y, zoom }: Crop) -> Picture {
        let (width, height) = (self.0.width(), self.0.height());
        let shortest = width.min(height);
        let side = ((shortest as f32 / zoom).round() as u32).clamp(1, shortest);
        let start = |center: f32, length: u32| {
            let start = center * length as f32 - side as f32 / 2.0;
            (start.round().max(0.0) as u32).min(length - side)
        };
        let part = self.0.crop_imm(start(x, width), start(y, height), side, side);
        let mut picture = part.resize_exact(SIZE, SIZE, FilterType::Lanczos3).into_rgba8();
        for (x, y, pixel) in picture.enumerate_pixels_mut() {
            round(x, y, pixel);
        }
        Picture(picture)
    }
}

#[derive(PartialEq)]
pub struct Picture(RgbaImage);

impl Picture {
    /// Reads any supported picture as a logo, whole.
    pub fn own_logo(path: &Path) -> ImageResult<Self> {
        Ok(Self::logo(&open(path)?))
    }

    /// Reads the PNG logo of a site.
    pub fn site_logo(png: &[u8]) -> ImageResult<Self> {
        Ok(Self::logo(&image::load_from_memory_with_format(png, ImageFormat::Png)?))
    }

    fn logo(picture: &DynamicImage) -> Self {
        Self(picture.resize(LOGO_SIZE, LOGO_SIZE, FilterType::Lanczos3).into_rgba8())
    }

    /// The saved picture of an account, if it has a readable one.
    pub fn load(data_dir: &Path, kind: Kind, id: i32) -> Option<Self> {
        Some(Self(image::open(file(data_dir, kind, id)).ok()?.into_rgba8()))
    }

    pub fn save(&self, data_dir: &Path, kind: Kind, id: i32) -> ImageResult<()> {
        let file = file(data_dir, kind, id);
        fs::create_dir_all(file.parent().expect("the file is inside a folder"))?;
        self.0.save(file)
    }

    pub fn delete(data_dir: &Path, kind: Kind, id: i32) -> io::Result<()> {
        match fs::remove_file(file(data_dir, kind, id)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    pub fn to_slint(&self) -> slint::Image {
        to_slint(&self.0)
    }
}

fn to_slint(picture: &RgbaImage) -> slint::Image {
    let (width, height) = picture.dimensions();
    slint::Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        picture.as_raw(),
        width,
        height,
    ))
}

/// A picture from the color and opacity of each pixel.
pub fn from_pixels(pixels: &[u8], side: u32) -> slint::Image {
    slint::Image::from_rgba8(SharedPixelBuffer::clone_from_slice(pixels, side, side))
}

/// A copy with the exact size it is shown at, in pixels. The window shrinks pictures without
/// smoothing them, so big ones would look jagged. Vector pictures do not need it.
pub fn shrink(image: &slint::Image, side: u32) -> slint::Image {
    let Some(pixels) = image.to_rgba8_premultiplied() else { return image.clone() };
    let (width, height) = (pixels.width(), pixels.height());
    if width.max(height) <= side {
        return image.clone();
    }
    let picture = RgbaImage::from_raw(width, height, pixels.as_bytes().to_vec())
        .expect("the buffer has the size it says");
    let small = DynamicImage::from(picture).resize(side, side, FilterType::Triangle).into_rgba8();
    slint::Image::from_rgba8_premultiplied(SharedPixelBuffer::clone_from_slice(
        small.as_raw(),
        small.width(),
        small.height(),
    ))
}

fn open(path: &Path) -> ImageResult<DynamicImage> {
    let mut decoder = ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
    // Phones save photos sideways and note how to turn them.
    let orientation = decoder.orientation()?;
    let mut picture = DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(orientation);
    Ok(picture)
}

fn file(data_dir: &Path, kind: Kind, id: i32) -> PathBuf {
    let folder = match kind {
        Kind::Photo => "photos",
        Kind::SiteLogo => "logos",
        Kind::OwnLogo => "own-logos",
    };
    data_dir.join(folder).join(format!("{id}.png"))
}

/// Makes a pixel transparent outside the circle. The edge is smooth.
fn round(x: u32, y: u32, pixel: &mut Rgba<u8>) {
    let radius = SIZE as f32 / 2.0;
    let distance = (x as f32 + 0.5 - radius).hypot(y as f32 + 0.5 - radius);
    let coverage = (radius - distance + 0.5).clamp(0.0, 1.0);
    pixel[3] = (f32::from(pixel[3]) * coverage).round() as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_saves_loads_and_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("wide.png");
        RgbaImage::from_pixel(300, 90, Rgba([10, 20, 30, 255])).save(&source).unwrap();

        let photo = Original::open(&source).unwrap().crop(Crop { x: 0.5, y: 0.5, zoom: 1.0 });
        assert_eq!(photo.0.dimensions(), (SIZE, SIZE));
        assert_eq!(photo.0[(SIZE / 2, SIZE / 2)], Rgba([10, 20, 30, 255]));
        assert_eq!(photo.0[(0, 0)][3], 0, "the corner is transparent");

        let logo = Picture::own_logo(&source).unwrap();
        assert_eq!(logo.0.dimensions(), (48, 14), "a logo is not cropped");

        photo.save(dir.path(), Kind::Photo, 7).unwrap();
        assert!(
            Picture::load(dir.path(), Kind::SiteLogo, 7).is_none(),
            "photos and logos are apart"
        );
        assert_eq!(Picture::load(dir.path(), Kind::Photo, 7).unwrap().0, photo.0);
        Picture::delete(dir.path(), Kind::Photo, 7).unwrap();
        assert!(Picture::load(dir.path(), Kind::Photo, 7).is_none());
        Picture::delete(dir.path(), Kind::Photo, 7).expect("deleting twice is fine");
    }

    #[test]
    fn crops_where_it_is_told_and_never_outside() {
        // Red on the left half and blue on the right one.
        let half = |x, _| Rgba(if x < 200 { [255, 0, 0, 255] } else { [0, 0, 255, 255] });
        let original = Original(RgbaImage::from_fn(400, 100, half).into());
        let center = |crop| original.crop(crop).0[(SIZE / 2, SIZE / 2)];
        assert_eq!(center(Crop { x: 0.2, y: 0.5, zoom: 1.0 }), Rgba([255, 0, 0, 255]));
        assert_eq!(center(Crop { x: 0.8, y: 0.5, zoom: 4.0 }), Rgba([0, 0, 255, 255]));
        assert_eq!(center(Crop { x: 9.0, y: -9.0, zoom: 1.0 }), Rgba([0, 0, 255, 255]));
        // Even a single row of pixels.
        let line = Original(RgbaImage::from_fn(400, 1, half).into());
        line.crop(Crop { x: 0.5, y: 0.5, zoom: 4.0 });
        assert_eq!(original.shown_at(200).size().height, 50);
        assert_eq!(original.shown_at(900).size().width, 400, "it never enlarges");
    }

    #[test]
    fn shrinks_to_the_size_on_screen_with_smooth_edges() {
        // One black and one white column in turn: skipping pixels would keep only one color.
        let picture = RgbaImage::from_fn(48, 24, |x, _| {
            let gray = (x % 2) as u8 * 255;
            Rgba([gray, gray, gray, 255])
        });
        let big = Picture(picture).to_slint();
        let small = shrink(&big, 12);
        assert_eq!((small.size().width, small.size().height), (12, 6));
        let gray = small.to_rgba8().unwrap().as_slice()[30].r;
        assert!((110..=145).contains(&gray), "{gray}");
        assert_eq!(shrink(&small, 20).size().width, 12, "it never enlarges");
    }

    #[test]
    fn a_file_that_is_not_a_picture_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("fake.jpg");
        fs::write(&source, "hola").unwrap();
        assert!(Original::open(&source).is_err());
    }
}
