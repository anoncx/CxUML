use super::metrics::Font;
use crate::color::Color;
use crate::model::Style;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub modern: bool,
    pub dark: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub modern: bool,
    pub card: Color,
    pub head: Color,
    pub frame: Color,
    pub hair: Color,
    pub ink: Color,
    pub soft: Color,
    pub muted: Color,
    pub connector: Color,
    pub hollow: Color,
    pub note: Color,
    pub radius: f64,
}

const fn hex(v: u32) -> Color {
    Color::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub const SHEET_DARK: Color = hex(0x0d0d0e);
pub const SHEET_LIGHT: Color = hex(0xfdfdfc);

impl Look {
    pub const CLASSIC: Look = Look { modern: false, dark: false };

    pub fn palette(self) -> Palette {
        match (self.modern, self.dark) {
            (false, _) => Palette {
                modern: false,
                card: Color::WHITE,
                head: Color::WHITE,
                frame: Color::BLACK,
                hair: Color::BLACK,
                ink: Color::BLACK,
                soft: Color::BLACK,
                muted: Color::BLACK,
                connector: Color::BLACK,
                hollow: Color::WHITE,
                note: Color::WHITE,
                radius: 0.0,
            },
            (true, false) => Palette {
                modern: true,
                card: hex(0xffffff),
                head: hex(0xf4f4f2),
                frame: hex(0xd4d4d0),
                hair: hex(0xe8e8e5),
                ink: hex(0x1c1c1e),
                soft: hex(0x48484a),
                muted: hex(0x8e8e93),
                connector: hex(0x6e6e73),
                hollow: SHEET_LIGHT,
                note: hex(0xfff8c5),
                radius: 10.0,
            },
            (true, true) => Palette {
                modern: true,
                card: hex(0x1c1c1e),
                head: hex(0x2c2c2e),
                frame: hex(0x3a3a3c),
                hair: hex(0x333336),
                ink: hex(0xf2f2f2),
                soft: hex(0xc7c7cc),
                muted: hex(0x8e8e93),
                connector: hex(0x8e8e93),
                hollow: SHEET_DARK,
                note: hex(0x3a3423),
                radius: 10.0,
            },
        }
    }
}

fn light(c: Color) -> bool {
    let [r, g, b] = c.unit();
    0.2126 * r + 0.7152 * g + 0.0722 * b > 0.55
}

impl Palette {
    pub fn fill(&self, s: &Style) -> Color {
        s.fill.unwrap_or(self.card)
    }

    pub fn line(&self, s: &Style) -> Color {
        s.line.unwrap_or(self.frame)
    }

    pub fn edge(&self, s: &Style) -> Color {
        s.line.unwrap_or(self.connector)
    }

    pub fn text(&self, s: &Style) -> Color {
        match (s.text, s.fill) {
            (Some(t), _) => t,
            (None, Some(f)) if self.modern => {
                if light(f) {
                    hex(0x1c1c1e)
                } else {
                    hex(0xf2f2f2)
                }
            }
            _ => self.ink,
        }
    }

    pub fn member(&self, s: &Style) -> Color {
        if self.modern && s.text.is_none() && s.fill.is_none() {
            self.soft
        } else {
            self.text(s)
        }
    }

    pub fn font(&self, s: &Style) -> Font {
        Font::new(s.font_size).modern(self.modern)
    }
}
