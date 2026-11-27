use crate::render::metrics::{FAMILY, FONT_FILES};
use crate::render::Scene;
use image::ImageEncoder;
use resvg::{tiny_skia, usvg};
use std::sync::{Arc, OnceLock};

pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

fn options() -> &'static usvg::Options<'static> {
    static OPT: OnceLock<usvg::Options<'static>> = OnceLock::new();
    OPT.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        for data in FONT_FILES {
            db.load_font_data(data.to_vec());
        }
        db.set_sans_serif_family(FAMILY);
        usvg::Options { font_family: FAMILY.into(), fontdb: Arc::new(db), ..usvg::Options::default() }
    })
}

pub fn rasterize(scene: &Scene, scale: f64) -> Result<Bitmap, String> {
    let svg = super::svg::render(scene);
    let tree = usvg::Tree::from_str(&svg, options()).map_err(|e| e.to_string())?;
    let size = tree.size();
    let (w, h) = ((size.width() as f64 * scale).ceil() as u32, (size.height() as f64 * scale).ceil() as u32);
    let mut pixmap = tiny_skia::Pixmap::new(w.max(1), h.max(1)).ok_or("diagram is too large to export")?;
    pixmap.fill(tiny_skia::Color::WHITE);
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale as f32, scale as f32), &mut pixmap.as_mut());
    Ok(Bitmap { width: pixmap.width(), height: pixmap.height(), rgba: pixmap.take() })
}

pub fn png(scene: &Scene, scale: f64) -> Result<Vec<u8>, String> {
    let bmp = rasterize(scene, scale)?;
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out)
        .write_image(&bmp.rgba, bmp.width, bmp.height, image::ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

pub fn jpeg(scene: &Scene, scale: f64) -> Result<Vec<u8>, String> {
    let bmp = rasterize(scene, scale)?;
    let rgb: Vec<u8> = bmp.rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92)
        .encode(&rgb, bmp.width, bmp.height, image::ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    Ok(out)
}
