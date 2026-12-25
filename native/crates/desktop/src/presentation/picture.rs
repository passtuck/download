use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, Rgb, RgbImage, Rgba, RgbaImage};
use resvg::{tiny_skia, usvg};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::io::Cursor;

pub const VIEW: f32 = 280.;

pub const MAX_ZOOM: f32 = 4.;

const PHOTO: u32 = 256;

const MAX_PHOTO_BYTES: usize = 250 * 1024;

const FORMATS: [ImageFormat; 5] = [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP, ImageFormat::Gif, ImageFormat::Ico];

fn decode(bytes: &[u8], side: u32, memory: u64) -> Option<RgbaImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    if !FORMATS.contains(&reader.format()?) {
        return None;
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(side);
    limits.max_image_height = Some(side);
    limits.max_alloc = Some(memory);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let turn = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(turn);
    Some(image.into_rgba8())
}

fn premultiply(mut image: RgbaImage) -> RgbaImage {
    for p in image.pixels_mut().filter(|p| p[3] < 255) {
        for c in 0..3 {
            p[c] = (u32::from(p[c]) * u32::from(p[3]) / 255) as u8;
        }
    }
    image
}

fn scaled(image: &RgbaImage, factor: f32) -> RgbaImage {
    let size = |v: u32| ((v as f32 * factor).round() as u32).max(1);
    imageops::resize(image, size(image.width()), size(image.height()), FilterType::Triangle)
}

fn svg(bytes: &[u8], side: u32) -> Option<RgbaImage> {
    let mut options = usvg::Options::default();
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    options.image_href_resolver.resolve_data = Box::new(|mime, data, _| {
        let known = match mime {
            "image/png" => usvg::ImageKind::PNG,
            "image/jpeg" | "image/jpg" => usvg::ImageKind::JPEG,
            _ => return None,
        };
        let (w, h) = ImageReader::new(Cursor::new(&data[..])).with_guessed_format().ok()?.into_dimensions().ok()?;
        (w <= 2048 && h <= 2048).then(|| known(data))
    });
    let tree = usvg::Tree::from_data(bytes, &options).ok()?;
    let size = tree.size();
    let factor = side as f32 / size.width().max(size.height());
    let wanted = |v: f32| ((v * factor).round() as u32).max(1);
    let mut canvas = tiny_skia::Pixmap::new(wanted(size.width()), wanted(size.height()))?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(factor, factor), &mut canvas.as_mut());
    RgbaImage::from_raw(canvas.width(), canvas.height(), canvas.take())
}

pub fn read(bytes: &[u8], side: u32) -> Option<RgbaImage> {
    let Some(image) = decode(bytes, 4096, 96 * 1024 * 1024) else {
        return if image::guess_format(bytes).is_err() { svg(bytes, side) } else { None };
    };
    let image = premultiply(image);
    let factor = side as f32 / image.width().max(image.height()) as f32;
    Some(if factor < 1. { scaled(&image, factor) } else { image })
}

fn inside(x: f32, y: f32, side: f32, round: f32) -> f32 {
    let far = |v: f32| (round - v).max(v - (side - round)).max(0.);
    (round - far(x).hypot(far(y)) + 0.5).clamp(0., 1.)
}

fn picture(image: &RgbaImage) -> Image {
    Image::from_rgba8_premultiplied(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(image.as_raw(), image.width(), image.height()))
}

pub fn fit(source: &RgbaImage, side: u32) -> Image {
    picture(&scaled(source, side as f32 / source.width().max(source.height()) as f32))
}

pub fn cover(source: &RgbaImage, side: u32, round: u32) -> Image {
    let full = scaled(source, side as f32 / source.width().min(source.height()) as f32);
    let (x, y) = (full.width().saturating_sub(side) / 2, full.height().saturating_sub(side) / 2);
    let mut cut = imageops::crop_imm(&full, x, y, side, side).to_image();
    let (width, round) = (cut.width() as f32, round.min(side / 2) as f32);
    for (x, y, p) in cut.enumerate_pixels_mut() {
        let part = inside(x as f32 + 0.5, y as f32 + 0.5, width, round);
        p.0 = p.0.map(|c| (f32::from(c) * part).round() as u8);
    }
    picture(&cut)
}

pub struct Cropper {
    pub round: f32,
    levels: Vec<RgbaImage>,
    zoom: f32,
    x: f32,
    y: f32,
    from: (f32, f32),
}

impl Cropper {
    pub fn open(bytes: &[u8]) -> Option<Self> {
        let image = decode(bytes, 20_000, 512 * 1024 * 1024)?;
        let factor = 1600. / image.width().min(image.height()) as f32;
        let mut levels = vec![if factor < 1. { scaled(&image, factor) } else { image }];
        while let Some(last) = levels.last().filter(|l| l.width().min(l.height()) > 2 * VIEW as u32) {
            levels.push(scaled(last, 0.5));
        }
        let mut crop = Self { round: VIEW / 2., levels, zoom: 1., x: 0., y: 0., from: (0., 0.) };
        let (w, h) = crop.size();
        crop.move_to((VIEW - w) / 2., (VIEW - h) / 2.);
        Some(crop)
    }

    fn scale(&self) -> f32 {
        let (w, h) = self.levels[0].dimensions();
        VIEW / w.min(h) as f32 * self.zoom
    }

    fn size(&self) -> (f32, f32) {
        let (w, h) = self.levels[0].dimensions();
        (w as f32 * self.scale(), h as f32 * self.scale())
    }

    fn move_to(&mut self, x: f32, y: f32) {
        let (w, h) = self.size();
        self.x = x.max(VIEW - w).min(0.);
        self.y = y.max(VIEW - h).min(0.);
    }

    pub fn grab(&mut self) {
        self.from = (self.x, self.y);
    }

    pub fn drag(&mut self, x: f32, y: f32) {
        self.move_to(self.from.0 + x, self.from.1 + y);
    }

    pub fn zoom(&mut self, zoom: f32) {
        let half = VIEW / 2.;
        let grown = zoom.clamp(1., MAX_ZOOM) / self.zoom;
        self.zoom *= grown;
        self.move_to(half - (half - self.x) * grown, half - (half - self.y) * grown);
    }

    pub fn view(&self, side: u32) -> Image {
        let dense = side as f32 / VIEW;
        let mut step = 1. / (self.scale() * dense);
        let mut level = 0;
        while step >= 1.5 && level + 1 < self.levels.len() {
            step /= 2.;
            level += 1;
        }
        let source = &self.levels[level];
        let (left, top) = (-self.x * dense, -self.y * dense);
        let (w, h) = (source.width() - 1, source.height() - 1);
        let view = RgbaImage::from_fn(side, side, |x, y| {
            let sx = ((x as f32 + 0.5 + left) * step - 0.5).clamp(0., w as f32);
            let sy = ((y as f32 + 0.5 + top) * step - 0.5).clamp(0., h as f32);
            let (x0, y0) = (sx as u32, sy as u32);
            let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
            let (x1, y1) = ((x0 + 1).min(w), (y0 + 1).min(h));
            let near = [(x0, y0, (1. - fx) * (1. - fy)), (x1, y0, fx * (1. - fy)), (x0, y1, (1. - fx) * fy), (x1, y1, fx * fy)];
            let (px, py) = ((x as f32 + 0.5) / dense, (y as f32 + 0.5) / dense);
            let edge = |v: f32| (v - VIEW / 2.).abs() - (VIEW / 2. - self.round);
            let (ex, ey) = (edge(px), edge(py));
            let away = self.round - ex.max(0.).hypot(ey.max(0.)) - ex.max(ey).min(0.);
            let circle = (away * dense + 0.5).clamp(0., 1.);
            let ring = (circle - ((away - 1.) * dense + 0.5).clamp(0., 1.)) * 0.6;
            let light = 0.45 + 0.55 * circle;
            let corner = inside(px, py, VIEW, 8.);
            let mut out = [0u8; 4];
            for c in 0..3 {
                let value: f32 =
                    near.iter().map(|(x, y, part)| (source[(*x, *y)][c] as f32) * source[(*x, *y)][3] as f32 / 255. * part).sum();
                out[c] = ((value * light * (1. - ring) + 255. * ring) * corner).round() as u8;
            }
            out[3] = (255. * corner).round() as u8;
            Rgba(out)
        });
        picture(&view)
    }

    pub fn save(&self) -> Option<Vec<u8>> {
        let source = &self.levels[0];
        let scale = self.scale();
        let side = ((VIEW / scale).round() as u32).clamp(1, source.width().min(source.height()));
        let at = |v: f32, most: u32| ((-v / scale).round() as u32).min(most - side);
        let cut = imageops::crop_imm(source, at(self.x, source.width()), at(self.y, source.height()), side, side).to_image();
        let small = imageops::resize(&premultiply(cut), PHOTO, PHOTO, FilterType::Triangle);
        let mut out = Vec::new();
        if small.pixels().any(|p| p[3] < 255) {
            let mut plain = small.clone();
            for p in plain.pixels_mut().filter(|p| p[3] > 0) {
                for c in 0..3 {
                    p[c] = (u32::from(p[c]) * 255 / u32::from(p[3])).min(255) as u8;
                }
            }
            plain.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).ok()?;
            if out.len() <= MAX_PHOTO_BYTES {
                return Some(out);
            }
            out.clear();
        }
        let flat = RgbImage::from_fn(PHOTO, PHOTO, |x, y| {
            let p = small[(x, y)];
            Rgb([0, 1, 2].map(|c| p[c].saturating_add(255 - p[3])))
        });
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&flat).ok()?;
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, paint: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let mut out = Vec::new();
        let image = RgbaImage::from_fn(w, h, |x, y| Rgba(paint(x, y)));
        image.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).unwrap();
        out
    }

    #[test]
    fn svg_cannot_reach_outside_files() {
        let path = std::env::temp_dir().join(format!("passtuck-svg-{}.png", std::process::id()));
        std::fs::write(&path, png(8, 8, |_, _| [255, 0, 0, 255])).unwrap();
        for href in [path.display().to_string(), format!("file:///{}", path.display()).replace('\\', "/")] {
            let text = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><image width="8" height="8" href="{href}"/></svg>"#
            );
            let drawn = read(text.as_bytes(), 8).unwrap();
            assert!(drawn.pixels().all(|p| p[3] == 0));
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn refuses_what_is_not_a_picture() {
        assert!(read(b"<html></html>", 64).is_none());
        assert!(read(b"", 64).is_none());
        assert!(read(&png(5000, 1, |_, _| [0; 4]), 64).is_none());
        assert!(Cropper::open(b"<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'/>").is_none());
    }

    #[test]
    fn crops_the_chosen_part() {
        let bytes = png(400, 200, |x, _| if x < 200 { [200, 0, 0, 255] } else { [0, 0, 200, 255] });
        let mut crop = Cropper::open(&bytes).unwrap();
        assert_eq!((crop.x, crop.y), (-140., 0.));
        crop.grab();
        crop.drag(500., 40.);
        assert_eq!((crop.x, crop.y), (0., 0.));
        let saved = image::load_from_memory(&crop.save().unwrap()).unwrap().into_rgb8();
        assert_eq!(saved.dimensions(), (256, 256));
        assert!(saved.pixels().all(|p| p[0] > 190 && p[2] < 10));
        crop.zoom(9.);
        assert_eq!(crop.zoom, 4.);
        crop.zoom(1.);
        crop.drag(-900., 0.);
        assert_eq!(crop.x, -280.);
        let saved = image::load_from_memory(&crop.save().unwrap()).unwrap().into_rgb8();
        assert!(saved.pixels().all(|p| p[2] > 190 && p[0] < 10));
    }
}
