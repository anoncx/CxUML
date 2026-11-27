use crate::geom::Rect;
use crate::render::metrics::{baseline, FAMILY};
use crate::render::path::{num, PathData};
use crate::render::{Align, Prim, Scene, Stroke};
use std::fmt::Write;

pub const MARGIN: f64 = 20.0;

pub fn frame(scene: &Scene) -> Rect {
    scene.bounds.inflate(MARGIN)
}

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

fn paint_attrs(fill: Option<crate::color::Color>, stroke: Option<Stroke>) -> String {
    let mut s = format!(" fill=\"{}\"", fill.map(|c| c.hex()).unwrap_or_else(|| "none".into()));
    if let Some(st) = stroke {
        let _ = write!(s, " stroke=\"{}\" stroke-width=\"{}\"", st.color.hex(), num(st.width));
        if st.dash {
            s.push_str(" stroke-dasharray=\"5 3\"");
        }
    }
    s
}

pub fn render(scene: &Scene) -> String {
    let f = frame(scene);
    let mut s = String::with_capacity(scene.prims.len() * 120);
    let _ = write!(
        s,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"{x} {y} {w} {h}\">\n<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"#ffffff\"/>\n<g transform=\"translate(0.5 0.5)\" font-family=\"{FAMILY}, Arial, Helvetica, sans-serif\">\n",
        x = num(f.x),
        y = num(f.y),
        w = num(f.w.ceil()),
        h = num(f.h.ceil()),
    );
    for prim in &scene.prims {
        let _ = match prim {
            Prim::Rect { rect, radius, fill, stroke } if *radius > 0.0 => {
                writeln!(s, "<path d=\"{}\"{}/>", PathData::rounded(rect, *radius).svg(), paint_attrs(*fill, *stroke))
            }
            Prim::Rect { rect, fill, stroke, .. } => writeln!(
                s,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{}/>",
                num(rect.x),
                num(rect.y),
                num(rect.w),
                num(rect.h),
                paint_attrs(*fill, *stroke)
            ),
            Prim::Path { path, fill, stroke } => {
                writeln!(s, "<path d=\"{}\"{}/>", path.svg(), paint_attrs(*fill, *stroke))
            }
            Prim::Text { rect, text, font, color, align } => {
                let (x, anchor) = match align {
                    Align::Left => (rect.x, "start"),
                    Align::Center => (rect.center().x, "middle"),
                };
                writeln!(
                    s,
                    "<text x=\"{}\" y=\"{}\" font-size=\"{}\"{}{} fill=\"{}\" text-anchor=\"{}\" xml:space=\"preserve\">{}</text>",
                    num(x),
                    num(baseline(rect.y, rect.h, *font)),
                    num(font.size),
                    if font.bold { " font-weight=\"bold\"" } else { "" },
                    if font.italic { " font-style=\"italic\"" } else { "" },
                    color.hex(),
                    anchor,
                    escape(text)
                )
            }
        };
    }
    s.push_str("</g>\n</svg>\n");
    s
}
