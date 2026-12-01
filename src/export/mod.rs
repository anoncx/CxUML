pub mod mermaid;
pub mod pdf;
pub mod raster;
pub mod svg;

use crate::render::Scene;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    Svg,
    Pdf,
}

impl Format {
    pub const ALL: [Format; 4] = [Format::Png, Format::Jpeg, Format::Svg, Format::Pdf];

    pub fn extension(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Jpeg => "jpg",
            Format::Svg => "svg",
            Format::Pdf => "pdf",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Format::Png => "PNG Image",
            Format::Jpeg => "JPEG Image",
            Format::Svg => "SVG Vector",
            Format::Pdf => "PDF Document",
        }
    }
}

pub fn encode(scene: &Scene, format: Format) -> Result<Vec<u8>, String> {
    match format {
        Format::Png => raster::png(scene, 2.0),
        Format::Jpeg => raster::jpeg(scene, 2.0),
        Format::Svg => Ok(svg::render(scene).into_bytes()),
        Format::Pdf => Ok(pdf::render(scene)),
    }
}

pub fn write(scene: &Scene, format: Format, path: &Path) -> Result<(), String> {
    let bytes = encode(scene, format)?;
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}
