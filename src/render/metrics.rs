use std::sync::OnceLock;
use ttf_parser::Face;

pub const FAMILY: &str = "Liberation Sans";

pub const FONT_FILES: [&[u8]; 4] = [
    include_bytes!("../../ui/fonts/LiberationSans-Regular.ttf"),
    include_bytes!("../../ui/fonts/LiberationSans-Bold.ttf"),
    include_bytes!("../../ui/fonts/LiberationSans-Italic.ttf"),
    include_bytes!("../../ui/fonts/LiberationSans-BoldItalic.ttf"),
];

const MODERN_GLYPH: f64 = 0.94;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Font {
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    pub modern: bool,
}

impl Font {
    pub const fn new(size: f64) -> Self {
        Self { size, bold: false, italic: false, modern: false }
    }

    pub const fn bold(self, bold: bool) -> Self {
        Self { bold, ..self }
    }

    pub const fn italic(self, italic: bool) -> Self {
        Self { italic, ..self }
    }

    pub const fn modern(self, modern: bool) -> Self {
        Self { modern, ..self }
    }

    pub fn line(&self) -> f64 {
        (self.size + 2.0).round()
    }

    pub fn glyph(&self) -> f64 {
        if self.modern {
            self.size * MODERN_GLYPH
        } else {
            self.size
        }
    }

    pub fn ascent(&self) -> f64 {
        self.size * 0.905
    }

    fn slot(&self) -> usize {
        self.bold as usize + 2 * self.italic as usize
    }
}

struct Metrics {
    faces: Vec<Face<'static>>,
    ascii: Vec<[f32; 95]>,
    upem: Vec<f32>,
}

fn metrics() -> &'static Metrics {
    static M: OnceLock<Metrics> = OnceLock::new();
    M.get_or_init(|| {
        let faces: Vec<Face<'static>> = FONT_FILES
            .iter()
            .map(|b| Face::parse(b, 0).expect("embedded font must parse"))
            .collect();
        let ascii = faces
            .iter()
            .map(|face| {
                let mut row = [0f32; 95];
                for (i, c) in (32u8..127).enumerate() {
                    row[i] = advance(face, c as char);
                }
                row
            })
            .collect();
        let upem = faces.iter().map(|f| f.units_per_em() as f32).collect();
        Metrics { faces, ascii, upem }
    })
}

fn advance(face: &Face, c: char) -> f32 {
    face.glyph_index(c)
        .or_else(|| face.glyph_index('?'))
        .and_then(|g| face.glyph_hor_advance(g))
        .unwrap_or(0) as f32
}

pub fn text_width(text: &str, font: Font) -> f64 {
    let m = metrics();
    let slot = font.slot();
    let units: f32 = text
        .chars()
        .map(|c| match c as u32 {
            32..=126 => m.ascii[slot][c as usize - 32],
            _ => advance(&m.faces[slot], c),
        })
        .sum();
    units as f64 * font.size / m.upem[slot] as f64
}

pub fn wrap(text: &str, font: Font, max: f64) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if !line.is_empty() && text_width(&candidate, font) > max {
                out.push(std::mem::replace(&mut line, word.to_string()));
            } else {
                line = candidate;
            }
        }
        out.push(line);
    }
    out
}

pub fn widest(lines: &[String], font: Font) -> f64 {
    lines.iter().map(|l| text_width(l, font)).fold(0.0, f64::max)
}

pub fn baseline(top: f64, height: f64, font: Font) -> f64 {
    top + (height - font.size * 1.117) / 2.0 + font.ascent()
}
