use super::svg::frame;
use crate::color::Color;
use crate::geom::Pt;
use crate::render::metrics::{baseline, text_width};
use crate::render::path::{num, Op, PathData};
use crate::render::{Align, Prim, Scene, Stroke};
use std::fmt::Write;

const FONTS: [&str; 4] = ["Helvetica", "Helvetica-Bold", "Helvetica-Oblique", "Helvetica-BoldOblique"];

struct Canvas {
    out: String,
    origin: Pt,
    height: f64,
}

impl Canvas {
    fn pt(&self, p: Pt) -> (String, String) {
        (num(p.x - self.origin.x), num(self.height - (p.y - self.origin.y)))
    }

    fn color(&mut self, c: Color, op: &str) {
        let [r, g, b] = c.unit();
        let _ = writeln!(self.out, "{} {} {} {op}", num(r), num(g), num(b));
    }

    fn path(&mut self, path: &PathData, fill: Option<Color>, stroke: Option<Stroke>) {
        if let Some(c) = fill {
            self.color(c, "rg");
        }
        if let Some(s) = stroke {
            self.color(s.color, "RG");
            let _ = writeln!(self.out, "{} w {} d", num(s.width), if s.dash { "[5 3] 0" } else { "[] 0" });
        }
        for op in &path.0 {
            let _ = match *op {
                Op::M(p) => {
                    let (x, y) = self.pt(p);
                    writeln!(self.out, "{x} {y} m")
                }
                Op::L(p) => {
                    let (x, y) = self.pt(p);
                    writeln!(self.out, "{x} {y} l")
                }
                Op::C(a, b, p) => {
                    let ((ax, ay), (bx, by), (x, y)) = (self.pt(a), self.pt(b), self.pt(p));
                    writeln!(self.out, "{ax} {ay} {bx} {by} {x} {y} c")
                }
                Op::Z => writeln!(self.out, "h"),
            };
        }
        let paint = match (fill.is_some(), stroke.is_some()) {
            (true, true) => "B",
            (true, false) => "f",
            (false, true) => "S",
            _ => "n",
        };
        let _ = writeln!(self.out, "{paint}");
    }
}

fn encode(text: &str) -> String {
    let mut s = String::with_capacity(text.len() + 2);
    s.push('(');
    for c in text.chars() {
        match c {
            '(' | ')' | '\\' => {
                s.push('\\');
                s.push(c);
            }
            ' '..='~' => s.push(c),
            '\u{a0}'..='\u{ff}' => {
                let _ = write!(s, "\\{:03o}", c as u32);
            }
            _ => s.push('?'),
        }
    }
    s.push(')');
    s
}

pub fn render(scene: &Scene) -> Vec<u8> {
    let f = frame(scene);
    let mut c = Canvas { out: String::new(), origin: Pt::new(f.x, f.y), height: f.h };
    c.path(&PathData::polygon(&[Pt::new(f.x, f.y), Pt::new(f.right(), f.y), Pt::new(f.right(), f.bottom()), Pt::new(f.x, f.bottom())]), Some(Color::WHITE), None);
    for prim in &scene.prims {
        match prim {
            Prim::Rect { rect, radius, fill, stroke } => {
                let path = if *radius > 0.0 {
                    PathData::rounded(rect, *radius)
                } else {
                    PathData::polygon(&[
                        Pt::new(rect.x, rect.y),
                        Pt::new(rect.right(), rect.y),
                        Pt::new(rect.right(), rect.bottom()),
                        Pt::new(rect.x, rect.bottom()),
                    ])
                };
                c.path(&path, *fill, *stroke);
            }
            Prim::Path { path, fill, stroke } => c.path(path, *fill, *stroke),
            Prim::Text { rect, text, font, color, align } => {
                let w = text_width(text, *font);
                let x = match align {
                    Align::Left => rect.x,
                    Align::Center => rect.center().x - w / 2.0,
                };
                let (px, py) = c.pt(Pt::new(x, baseline(rect.y, rect.h, *font)));
                c.color(*color, "rg");
                let slot = 1 + font.bold as usize + 2 * font.italic as usize;
                let _ = writeln!(c.out, "BT /F{slot} {} Tf {px} {py} Td {} Tj ET", num(font.size), encode(text));
            }
        }
    }
    let content = c.out;
    let fonts: String = (1..=4).map(|i| format!("/F{i} {} 0 R ", 4 + i)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << {fonts}>> >> /Contents 4 0 R >>",
            num(f.w),
            num(f.h)
        ),
        format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
    ];
    objects.extend(
        FONTS.iter().map(|name| format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>")),
    );
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::with_capacity(objects.len());
    for (i, obj) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        let _ = write!(pdf, "{} 0 obj\n{obj}\nendobj\n", i + 1);
    }
    let xref = pdf.len();
    let _ = write!(pdf, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for o in offsets {
        let _ = writeln!(pdf, "{o:010} 00000 n ");
    }
    let _ = write!(pdf, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1);
    pdf.into_bytes()
}
