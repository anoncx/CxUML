use super::look::Palette;
use super::metrics::{text_width, widest, wrap, Font};
use super::path::PathData;
use super::scene::{Align, NodeHit, Painter, RowHit, Stroke};
use crate::color::Color;
use crate::geom::{Outline, Pt, Rect};
use crate::model::text::{column_key, format_attribute, format_operation, format_slot};
use crate::model::{Element, Kind, MemberKind, Shape, Style, View};

const PAD: f64 = 5.0;
const LANE_HEADER: f64 = 26.0;
const LIFELINE_HEAD: f64 = 40.0;
const NODE_DEPTH: f64 = 10.0;
const ICON: f64 = 24.0;
const KEY_GAP: f64 = 8.0;
const COLUMN_GAP: f64 = 14.0;
const NULL_GAP: f64 = 10.0;
const DIVIDER_GAP: f64 = 6.0;

#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub rect: Rect,
    pub anchor: Rect,
    pub outline: Outline,
    pub lifeline: bool,
    pub container: bool,
}

struct Row {
    text: String,
    font: Font,
    underline: bool,
    member: Option<(MemberKind, usize)>,
    key: &'static str,
    ty: String,
    nullable: bool,
}

impl Row {
    fn plain(text: String, font: Font) -> Self {
        Self { text, font, underline: false, member: None, key: "", ty: String::new(), nullable: false }
    }
}

#[derive(Clone, Copy, Default)]
struct Columns {
    key: f64,
    name: f64,
    ty: f64,
    nullable: f64,
}

impl Columns {
    fn name_x(&self) -> f64 {
        if self.key > 0.0 {
            self.key + KEY_GAP
        } else {
            0.0
        }
    }

    fn type_x(&self) -> f64 {
        self.name_x() + self.name + COLUMN_GAP
    }

    fn width(&self) -> f64 {
        let named = self.name_x() + self.name;
        let typed = if self.ty > 0.0 { self.type_x() + self.ty } else { named };
        if self.nullable > 0.0 {
            typed + NULL_GAP + self.nullable
        } else {
            typed
        }
    }
}

struct Compartments {
    name: Vec<Row>,
    bodies: Vec<Vec<Row>>,
    columns: Option<Columns>,
    divider: Option<usize>,
}

fn stereotype_of(e: &Element) -> Option<String> {
    let implied = match e.kind {
        Kind::Interface => "interface",
        Kind::Enumeration => "enumeration",
        Kind::DataType => "dataType",
        Kind::Artifact => "artifact",
        Kind::DbView => "view",
        _ => "",
    };
    let s = if e.stereotype.is_empty() { implied } else { e.stereotype.as_str() };
    (!s.is_empty()).then(|| format!("«{s}»"))
}

fn compartments(e: &Element, style: &Style, pal: &Palette) -> Compartments {
    let font = pal.font(style);
    let mut name = Vec::new();
    if let Some(s) = stereotype_of(e) {
        name.push(Row::plain(s, font));
    }
    let title = Row {
        underline: e.kind == Kind::Object,
        ..Row::plain(e.name.clone(), font.bold(true).italic(e.is_abstract))
    };
    name.push(title);
    let visible = |id: &str| !style.hidden.iter().any(|h| h == id);
    let attributes = || -> Vec<Row> {
        e.attributes
            .iter()
            .enumerate()
            .filter(|(_, a)| visible(&a.id) && (!style.keys_only || !e.kind.is_table() || a.primary || a.foreign))
            .map(|(i, a)| {
                let table = e.kind.is_table();
                Row {
                    text: match e.kind {
                        Kind::Object => format_slot(a),
                        _ if table => a.name.clone(),
                        _ => format_attribute(a, style.show_visibility),
                    },
                    font,
                    underline: a.is_static,
                    member: Some((MemberKind::Attribute, i)),
                    key: if table { column_key(a) } else { "" },
                    ty: if table && style.show_signature { a.ty.clone() } else { String::new() },
                    nullable: table && style.show_visibility && a.nullable && !a.primary,
                }
            })
            .collect()
    };
    let operations = || -> Vec<Row> {
        e.operations
            .iter()
            .enumerate()
            .filter(|(_, o)| visible(&o.id))
            .map(|(i, o)| Row {
                underline: o.is_static,
                member: Some((MemberKind::Operation, i)),
                ..Row::plain(format_operation(o, style.show_visibility, style.show_signature), font.italic(o.is_abstract))
            })
            .collect()
    };
    let mut bodies = Vec::new();
    match e.kind {
        Kind::Enumeration => {
            bodies.push(
                e.literals
                    .iter()
                    .enumerate()
                    .map(|(i, l)| Row { member: Some((MemberKind::Literal, i)), ..Row::plain(l.clone(), font) })
                    .collect(),
            );
            if style.show_attributes {
                bodies.push(attributes());
            }
            if style.show_operations {
                bodies.push(operations());
            }
        }
        Kind::Object | Kind::Entity | Kind::DbView => bodies.push(attributes()),
        _ => {
            if style.show_attributes {
                bodies.push(attributes());
            }
            if style.show_operations {
                bodies.push(operations());
            }
        }
    }
    let all_empty = bodies.iter().all(Vec::is_empty);
    let mut kept = false;
    bodies.retain(|b| {
        let keep = !b.is_empty() || (all_empty && !kept);
        kept |= keep;
        keep
    });
    let columns = e.kind.is_table().then(|| table_columns(bodies.first().map_or(&[], Vec::as_slice), font));
    let divider = bodies.first().filter(|_| e.kind.is_table()).and_then(|rows| {
        let keys = rows.iter().take_while(|r| matches!(r.key, "PK" | "PF")).count();
        (keys > 0 && keys < rows.len()).then_some(keys)
    });
    Compartments { name, bodies, columns, divider }
}

fn table_columns(rows: &[Row], font: Font) -> Columns {
    let widest = |text: fn(&Row) -> &str, font: Font| rows.iter().map(|r| text_width(text(r), font)).fold(0.0, f64::max);
    Columns {
        key: widest(|r| r.key, font.bold(true)),
        name: widest(|r| &r.text, font),
        ty: widest(|r| &r.ty, font),
        nullable: if rows.iter().any(|r| r.nullable) { text_width("N", font) } else { 0.0 },
    }
}

fn rows_height(rows: usize, font: Font, name: bool) -> f64 {
    let line = font.line();
    if name {
        2.0 * PAD + rows as f64 * line
    } else {
        (8.0 + rows as f64 * line).max(10.0)
    }
}

fn classifier_size(c: &Compartments, font: Font) -> (f64, f64) {
    let body_width = |r: &Row| c.columns.map_or_else(|| text_width(&r.text, r.font), |cols| cols.width());
    let w = c
        .name
        .iter()
        .map(|r| text_width(&r.text, r.font))
        .chain(c.bodies.iter().flatten().map(body_width))
        .fold(0.0, f64::max)
        + 2.0 * PAD;
    let gap = if c.divider.is_some() { DIVIDER_GAP } else { 0.0 };
    let h = rows_height(c.name.len(), font, true) + c.bodies.iter().map(|b| rows_height(b.len(), font, false) + gap).sum::<f64>();
    (w, h)
}

fn label_lines(e: &Element, font: Font, max: f64) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(s) = stereotype_of(e) {
        lines.push(s);
    }
    if e.kind.has_name() && !e.name.is_empty() {
        lines.extend(wrap(&e.name, font.bold(is_bold_label(e.kind)), max));
    }
    lines
}

fn is_bold_label(kind: Kind) -> bool {
    matches!(
        kind.shape(),
        Shape::Component | Shape::Artifact | Shape::Node | Shape::Frame | Shape::Lane | Shape::Package
    ) || kind == Kind::Lifeline
}

fn min_size(e: &Element, style: &Style, pal: &Palette) -> (f64, f64) {
    let font = pal.font(style);
    let line = font.line();
    match e.kind.shape() {
        Shape::Classifier if e.kind == Kind::Interface && style.icon => {
            (text_width(&e.name, font.bold(true)).max(ICON), ICON + line + PAD)
        }
        Shape::Classifier => classifier_size(&compartments(e, style, pal), font),
        Shape::Note | Shape::Text => {
            let lines = wrap(&e.name, font, f64::MAX);
            (widest(&lines, font) + 2.0 * PAD + 10.0, lines.len() as f64 * line + 2.0 * PAD)
        }
        Shape::Actor => (30.0, 50.0 + line),
        Shape::Dot | Shape::Bullseye | Shape::Cross | Shape::History | Shape::Circle => (14.0, 14.0),
        Shape::Bar => (8.0, 8.0),
        Shape::Diamond if e.kind.has_name() && !e.name.is_empty() => {
            let w = text_width(&e.name, font);
            (w * 1.6 + 20.0, line * 2.6)
        }
        Shape::Diamond => (24.0, 24.0),
        Shape::Lane => (60.0, 80.0),
        Shape::Lifeline => {
            let w = text_width(&e.name, font.bold(true)) + 4.0 * PAD;
            (w, LIFELINE_HEAD + 40.0)
        }
        _ => {
            let lines = label_lines(e, font, f64::MAX);
            let extra = match e.kind.shape() {
                Shape::Ellipse => (40.0, 20.0),
                Shape::Component | Shape::Artifact => (40.0, 10.0),
                Shape::Node => (20.0 + NODE_DEPTH, 10.0 + NODE_DEPTH),
                Shape::Package => (20.0, 25.0),
                Shape::Parallelogram => (40.0, 10.0),
                Shape::Predefined => (30.0, 10.0),
                Shape::Stadium => (30.0, 10.0),
                _ => (20.0, 10.0),
            };
            (widest(&lines, font.bold(is_bold_label(e.kind))) + extra.0, lines.len() as f64 * line + extra.1)
        }
    }
}

pub fn place(e: &Element, v: &View, pal: &Palette) -> Placed {
    let stored = v.rect().unwrap_or_default();
    let (mw, mh) = min_size(e, &v.style, pal);
    let rect = Rect::new(stored.x, stored.y, stored.w.max(mw), stored.h.max(mh));
    let outline = match e.kind.shape() {
        Shape::Ellipse | Shape::Dot | Shape::Bullseye | Shape::Cross | Shape::History | Shape::Circle => Outline::Ellipse,
        Shape::Diamond => Outline::Diamond,
        _ => Outline::Rect,
    };
    let (anchor, outline) = match e.kind.shape() {
        Shape::Classifier if e.kind == Kind::Interface && v.style.icon => {
            (Rect::new(rect.center().x - ICON / 2.0, rect.y, ICON, ICON), Outline::Ellipse)
        }
        Shape::Lifeline => (Rect::new(rect.x, rect.y, rect.w, LIFELINE_HEAD), outline),
        _ => (rect, outline),
    };
    Placed { rect, anchor, outline, lifeline: e.kind == Kind::Lifeline, container: e.kind.is_container() || e.kind == Kind::Lifeline }
}

fn centered_lines(p: &mut Painter, area: Rect, lines: &[String], e: &Element, font: Font, color: Color) -> Rect {
    let line = font.line();
    let total = lines.len() as f64 * line;
    let mut y = area.y + (area.h - total) / 2.0;
    let has_stereo = stereotype_of(e).is_some();
    for (i, l) in lines.iter().enumerate() {
        let is_stereo = has_stereo && i == 0;
        let f = if is_stereo { font } else { font.bold(is_bold_label(e.kind)) };
        p.text(Rect::new(area.x, y, area.w, line), l, f, color, Align::Center);
        y += line;
    }
    Rect::new(area.x, area.y + (area.h - total) / 2.0, area.w, total.max(line))
}

fn top_lines(p: &mut Painter, area: Rect, e: &Element, font: Font, color: Color) -> Rect {
    let lines = label_lines(e, font, (area.w - 2.0 * PAD).max(10.0));
    let h = lines.len() as f64 * font.line();
    centered_lines(p, Rect::new(area.x, area.y + PAD, area.w, h), &lines, e, font, color)
}

fn paint_classifier(p: &mut Painter, e: &Element, style: &Style, rect: Rect, pal: &Palette) -> (Rect, Vec<RowHit>) {
    let font = pal.font(style);
    let line = font.line();
    let frame = pal.line(style);
    let color = pal.text(style);
    let member = pal.member(style);
    let divider = if pal.modern && style.line.is_none() { pal.hair } else { frame };
    let c = compartments(e, style, pal);
    let name_h = rows_height(c.name.len(), font, true);
    let outline = if e.kind == Kind::DbView { Stroke::dashed(frame) } else { Stroke::solid(frame) };
    p.round_rect(rect, pal.radius, Some(pal.fill(style)), None);
    if pal.modern && style.fill.is_none() && !c.bodies.is_empty() {
        let band = Rect::new(rect.x, rect.y, rect.w, name_h);
        p.round_rect(band, pal.radius, Some(pal.head), None);
        p.rect(Rect::new(band.x, band.y + band.h / 2.0, band.w, band.h / 2.0), Some(pal.head), None);
    }
    p.round_rect(rect, pal.radius, None, Some(outline));
    let mut y = rect.y + (name_h - c.name.len() as f64 * line) / 2.0;
    let stereo = c.name.len() > 1;
    for (i, r) in c.name.iter().enumerate() {
        let row = Rect::new(rect.x + PAD, y, rect.w - 2.0 * PAD, line);
        let tint = if pal.modern && stereo && i == 0 { pal.muted } else { color };
        if r.underline {
            p.underlined(row, &r.text, r.font, tint, Align::Center);
        } else {
            p.text(row, &r.text, r.font, tint, Align::Center);
        }
        y += line;
    }
    let label = Rect::new(rect.x, rect.y, rect.w, name_h);
    let mut hits = Vec::new();
    let mut top = rect.y + name_h;
    let gap = if c.divider.is_some() { DIVIDER_GAP } else { 0.0 };
    let detail = if pal.modern { pal.muted } else { member };
    for body in &c.bodies {
        let h = rows_height(body.len(), font, false) + gap;
        p.line(Pt::new(rect.x, top), Pt::new(rect.right(), top), Stroke::solid(divider));
        let mut y = top + (h - gap - body.len() as f64 * line) / 2.0;
        for (i, r) in body.iter().enumerate() {
            if c.divider == Some(i) {
                let at = y + gap / 2.0;
                p.line(Pt::new(rect.x, at), Pt::new(rect.right(), at), Stroke::solid(divider));
                y += gap;
            }
            let left = rect.x + PAD;
            if let Some(cols) = c.columns {
                p.text(Rect::new(left, y, cols.key, line), r.key, font.bold(true), color, Align::Left);
                p.text(Rect::new(left + cols.name_x(), y, cols.name, line), &r.text, r.font, member, Align::Left);
                p.text(Rect::new(left + cols.type_x(), y, cols.ty, line), &r.ty, font, detail, Align::Left);
                if r.nullable {
                    p.text(Rect::new(rect.right() - PAD - cols.nullable, y, cols.nullable, line), "N", font, detail, Align::Left);
                }
            } else {
                let row = Rect::new(left, y, rect.w - 2.0 * PAD, line);
                if r.underline {
                    p.underlined(row, &r.text, r.font, member, Align::Left);
                } else {
                    p.text(row, &r.text, r.font, member, Align::Left);
                }
            }
            if let Some((kind, index)) = r.member {
                hits.push(RowHit { rect: Rect::new(rect.x, y, rect.w, line), kind, index });
            }
            y += line;
        }
        top += h;
    }
    (label, hits)
}

fn actor(p: &mut Painter, r: Rect, stroke: Stroke, fill: Color) -> Rect {
    let fig_h = (r.h - 20.0).max(30.0);
    let cx = r.center().x;
    let unit = fig_h / 8.0;
    let head = Rect::new(cx - unit, r.y, 2.0 * unit, 2.0 * unit);
    p.path(PathData::ellipse(&head), Some(fill), Some(stroke));
    let neck = Pt::new(cx, r.y + 2.0 * unit);
    let hip = Pt::new(cx, r.y + 5.0 * unit);
    let arm_y = r.y + 3.2 * unit;
    let mut body = PathData::default();
    body.move_to(neck)
        .line_to(hip)
        .move_to(Pt::new(cx - 2.2 * unit, arm_y))
        .line_to(Pt::new(cx + 2.2 * unit, arm_y))
        .move_to(Pt::new(cx - 2.0 * unit, r.y + fig_h))
        .line_to(hip)
        .line_to(Pt::new(cx + 2.0 * unit, r.y + fig_h));
    p.path(body, None, Some(stroke));
    Rect::new(r.x - 40.0, r.y + fig_h + 2.0, r.w + 80.0, 18.0)
}

fn component_icon(p: &mut Painter, r: Rect, stroke: Stroke, fill: Color) {
    let (w, h) = (14.0, 16.0);
    let icon = Rect::new(r.right() - w - 8.0, r.y + 6.0, w, h);
    p.rect(icon, Some(fill), Some(stroke));
    for dy in [3.0, 9.0] {
        p.rect(Rect::new(icon.x - 4.0, icon.y + dy, 8.0, 4.0), Some(fill), Some(stroke));
    }
}

fn artifact_icon(p: &mut Painter, r: Rect, stroke: Stroke, fill: Color) {
    let (x, y, w, h, f) = (r.right() - 20.0, r.y + 6.0, 12.0, 15.0, 4.0);
    p.path(
        PathData::polygon(&[
            Pt::new(x, y),
            Pt::new(x + w - f, y),
            Pt::new(x + w, y + f),
            Pt::new(x + w, y + h),
            Pt::new(x, y + h),
        ]),
        Some(fill),
        Some(stroke),
    );
    p.path(PathData::polyline(&[Pt::new(x + w - f, y), Pt::new(x + w - f, y + f), Pt::new(x + w, y + f)]), None, Some(stroke));
}

pub fn paint(p: &mut Painter, e: &Element, v: &View, placed: &Placed, pal: &Palette) -> NodeHit {
    let r = placed.rect;
    let style = &v.style;
    let font = pal.font(style);
    let line = font.line();
    let stroke = Stroke::solid(pal.line(style));
    let solid = if pal.modern && style.line.is_none() { pal.ink } else { pal.line(style) };
    let fill = if e.kind == Kind::Note && style.fill.is_none() { pal.note } else { pal.fill(style) };
    let color = pal.text(style);
    let soft = pal.radius;
    let inner = Rect::new(r.x + PAD, r.y, r.w - 2.0 * PAD, r.h);
    let mut rows = Vec::new();
    let label = match e.kind.shape() {
        Shape::Classifier if e.kind == Kind::Interface && style.icon => {
            p.path(PathData::ellipse(&placed.anchor), Some(fill), Some(stroke));
            let row = Rect::new(r.x - 40.0, placed.anchor.bottom() + 3.0, r.w + 80.0, line);
            p.text(row, &e.name, font.bold(true), color, Align::Center);
            row
        }
        Shape::Classifier => {
            let (label, hits) = paint_classifier(p, e, style, r, pal);
            rows = hits;
            label
        }
        Shape::Package => {
            let tab_w = (text_width(&e.name, font.bold(true)) + 20.0).min(r.w * 0.6).max(30.0).min(r.w / 2.0);
            let tab = Rect::new(r.x, r.y, tab_w, 14.0);
            p.rect(tab, Some(fill), Some(stroke));
            let body = Rect::new(r.x, r.y + 14.0, r.w, r.h - 14.0);
            p.rect(body, Some(fill), Some(stroke));
            top_lines(p, Rect::new(body.x, body.y, body.w, body.h), e, font, color)
        }
        Shape::Note => {
            let fold = 10.0;
            p.path(
                PathData::polygon(&[
                    Pt::new(r.x, r.y),
                    Pt::new(r.right() - fold, r.y),
                    Pt::new(r.right(), r.y + fold),
                    Pt::new(r.right(), r.bottom()),
                    Pt::new(r.x, r.bottom()),
                ]),
                Some(fill),
                Some(stroke),
            );
            p.path(
                PathData::polyline(&[
                    Pt::new(r.right() - fold, r.y),
                    Pt::new(r.right() - fold, r.y + fold),
                    Pt::new(r.right(), r.y + fold),
                ]),
                None,
                Some(stroke),
            );
            let lines = wrap(&e.name, font, f64::MAX);
            for (i, l) in lines.iter().enumerate() {
                p.text(Rect::new(r.x + PAD, r.y + PAD + i as f64 * line, r.w - 2.0 * PAD - fold, line), l, font, color, Align::Left);
            }
            r
        }
        Shape::Text => {
            let lines = wrap(&e.name, font, f64::MAX);
            for (i, l) in lines.iter().enumerate() {
                p.text(Rect::new(r.x + PAD, r.y + PAD + i as f64 * line, r.w - 2.0 * PAD, line), l, font, color, Align::Left);
            }
            r
        }
        Shape::Actor => {
            let name = actor(p, r, stroke, fill);
            let row = Rect::new(name.x, r.bottom() - line, name.w, line);
            p.text(row, &e.name, font.bold(true), color, Align::Center);
            row
        }
        Shape::Ellipse => {
            p.path(PathData::ellipse(&r), Some(fill), Some(stroke));
            let lines = label_lines(e, font, r.w * 0.8);
            centered_lines(p, inner, &lines, e, font, color)
        }
        Shape::Frame => {
            p.round_rect(r, soft, Some(fill), Some(stroke));
            top_lines(p, r, e, font, color)
        }
        Shape::Component => {
            p.round_rect(r, soft, Some(fill), Some(stroke));
            component_icon(p, r, stroke, fill);
            let lines = label_lines(e, font, r.w - 40.0);
            centered_lines(p, inner, &lines, e, font, color)
        }
        Shape::Artifact => {
            p.round_rect(r, soft, Some(fill), Some(stroke));
            artifact_icon(p, r, stroke, fill);
            let lines = label_lines(e, font, r.w - 40.0);
            centered_lines(p, inner, &lines, e, font, color)
        }
        Shape::Node => {
            let d = NODE_DEPTH;
            let front = Rect::new(r.x, r.y + d, r.w - d, r.h - d);
            p.path(
                PathData::polygon(&[
                    Pt::new(r.x, r.y + d),
                    Pt::new(r.x + d, r.y),
                    Pt::new(r.right(), r.y),
                    Pt::new(r.right(), r.bottom() - d),
                    Pt::new(r.right() - d, r.bottom()),
                    Pt::new(r.x, r.bottom()),
                ]),
                Some(fill),
                Some(stroke),
            );
            p.rect(front, Some(fill), Some(stroke));
            p.line(Pt::new(front.right(), front.y), Pt::new(r.right(), r.y), stroke);
            top_lines(p, front, e, font, color)
        }
        Shape::Dot => {
            p.path(PathData::ellipse(&r), Some(solid), Some(Stroke::solid(solid)));
            r
        }
        Shape::Bullseye => {
            p.path(PathData::ellipse(&r), Some(fill), Some(Stroke::solid(solid)));
            let k = (r.w.min(r.h) * 0.22).max(3.0);
            p.path(PathData::ellipse(&r.inflate(-k)), Some(solid), None);
            r
        }
        Shape::Cross => {
            p.path(PathData::ellipse(&r), Some(fill), Some(stroke));
            let c = r.center();
            let k = r.w.min(r.h) * 0.354;
            let mut x = PathData::default();
            x.move_to(Pt::new(c.x - k, c.y - k))
                .line_to(Pt::new(c.x + k, c.y + k))
                .move_to(Pt::new(c.x + k, c.y - k))
                .line_to(Pt::new(c.x - k, c.y + k));
            p.path(x, None, Some(stroke));
            r
        }
        Shape::History => {
            p.path(PathData::ellipse(&r), Some(fill), Some(stroke));
            p.text(Rect::new(r.x, r.center().y - line / 2.0, r.w, line), "H", font.bold(true), color, Align::Center);
            r
        }
        Shape::Circle => {
            p.path(PathData::ellipse(&r), Some(fill), Some(stroke));
            let lines = label_lines(e, font, r.w);
            centered_lines(p, r, &lines, e, font, color)
        }
        Shape::Rounded => {
            p.round_rect(r, soft.max(10.0).min(r.h / 2.0), Some(fill), Some(stroke));
            let lines = label_lines(e, font, r.w - 2.0 * PAD);
            centered_lines(p, inner, &lines, e, font, color)
        }
        Shape::Box => {
            p.round_rect(r, soft.min(r.h / 3.0), Some(fill), Some(stroke));
            let lines = label_lines(e, font, r.w - 2.0 * PAD);
            centered_lines(p, inner, &lines, e, font, color)
        }
        Shape::Diamond => {
            let c = r.center();
            p.path(
                PathData::polygon(&[Pt::new(c.x, r.y), Pt::new(r.right(), c.y), Pt::new(c.x, r.bottom()), Pt::new(r.x, c.y)]),
                Some(fill),
                Some(stroke),
            );
            let lines = label_lines(e, font, r.w * 0.6);
            centered_lines(p, r, &lines, e, font, color)
        }
        Shape::Bar => {
            p.round_rect(r, soft.min(r.w.min(r.h) / 2.0), Some(solid), None);
            r
        }
        Shape::Lane => {
            p.round_rect(r, soft, Some(fill), Some(stroke));
            let head = Rect::new(r.x, r.y, r.w, LANE_HEADER);
            p.line(Pt::new(r.x, head.bottom()), Pt::new(r.right(), head.bottom()), stroke);
            let lines = label_lines(e, font, r.w - 2.0 * PAD);
            centered_lines(p, head, &lines, e, font, color)
        }
        Shape::Lifeline => {
            let head = Rect::new(r.x, r.y, r.w, LIFELINE_HEAD);
            p.round_rect(head, soft, Some(fill), Some(stroke));
            let c = head.center().x;
            p.line(Pt::new(c, head.bottom()), Pt::new(c, r.bottom()), Stroke::dashed(if pal.modern { pal.muted } else { pal.line(style) }));
            let lines = label_lines(e, font, r.w - 2.0 * PAD);
            centered_lines(p, head, &lines, e, font, color)
        }
        Shape::Stadium => {
            p.round_rect(r, r.h / 2.0, Some(fill), Some(stroke));
            let lines = label_lines(e, font, r.w - r.h);
            centered_lines(p, inner, &lines, e, font, color)
        }
        Shape::Parallelogram => {
            let k = (r.h * 0.3).min(r.w / 4.0);
            p.path(
                PathData::polygon(&[
                    Pt::new(r.x + k, r.y),
                    Pt::new(r.right(), r.y),
                    Pt::new(r.right() - k, r.bottom()),
                    Pt::new(r.x, r.bottom()),
                ]),
                Some(fill),
                Some(stroke),
            );
            let lines = label_lines(e, font, r.w - 2.0 * k);
            centered_lines(p, inner, &lines, e, font, color)
        }
        Shape::Document => {
            let wave = (r.h * 0.12).min(10.0);
            let base = r.bottom() - wave;
            let mut d = PathData::default();
            d.move_to(Pt::new(r.x, r.y))
                .line_to(Pt::new(r.right(), r.y))
                .line_to(Pt::new(r.right(), base))
                .cubic_to(
                    Pt::new(r.right() - r.w * 0.25, base - 2.0 * wave),
                    Pt::new(r.x + r.w * 0.25, base + 2.0 * wave),
                    Pt::new(r.x, base),
                )
                .close();
            p.path(d, Some(fill), Some(stroke));
            let lines = label_lines(e, font, r.w - 2.0 * PAD);
            centered_lines(p, Rect::new(inner.x, inner.y, inner.w, inner.h - wave), &lines, e, font, color)
        }
        Shape::Predefined => {
            p.rect(r, Some(fill), Some(stroke));
            for x in [r.x + 10.0, r.right() - 10.0] {
                p.line(Pt::new(x, r.y), Pt::new(x, r.bottom()), stroke);
            }
            let lines = label_lines(e, font, r.w - 30.0);
            centered_lines(p, inner, &lines, e, font, color)
        }
    };
    NodeHit { view: v.id.clone(), rect: r, label, rows, font }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Attribute;
    use crate::render::Look;

    fn column(name: &str, ty: &str) -> Attribute {
        Attribute { name: name.into(), ty: ty.into(), ..Default::default() }
    }

    fn table() -> Element {
        let mut e = Element::new(Kind::Entity);
        e.name = "T".into();
        e.attributes = vec![
            Attribute { primary: true, ..column("id", "INTEGER") },
            Attribute { foreign: true, ..column("owner_id", "INTEGER") },
            column("note", "VARCHAR(255)"),
        ];
        e
    }

    fn view(style: Style) -> View {
        let mut v = View::node("t", Rect::new(0.0, 0.0, 10.0, 10.0));
        v.style = style;
        v
    }

    fn placed(e: &Element, style: Style) -> Placed {
        place(e, &view(style), &Look::CLASSIC.palette())
    }

    #[test]
    fn width_grows_with_the_type_column() {
        let e = table();
        let with_types = placed(&e, Style::default()).rect.w;
        let without = placed(&e, Style { show_signature: false, ..Style::default() }).rect.w;
        assert!(with_types > without);
    }

    #[test]
    fn nullable_marker_needs_room_only_when_shown() {
        let mut e = table();
        e.attributes[2].nullable = true;
        let shown = placed(&e, Style::default()).rect.w;
        let hidden = placed(&e, Style { show_visibility: false, ..Style::default() }).rect.w;
        assert!(shown > hidden);
    }

    #[test]
    fn keys_only_hides_plain_columns_and_keeps_row_indexes() {
        let e = table();
        let pal = Look::CLASSIC.palette();
        let style = Style { keys_only: true, ..Style::default() };
        let mut painter = Painter::default();
        let v = view(style.clone());
        let hit = paint(&mut painter, &e, &v, &placed(&e, style), &pal);
        assert_eq!(hit.rows.iter().map(|r| r.index).collect::<Vec<_>>(), [0, 1]);
    }

    #[test]
    fn divider_only_under_leading_primary_keys() {
        let pal = Look::CLASSIC.palette();
        let mut e = table();
        assert_eq!(compartments(&e, &Style::default(), &pal).divider, Some(1));
        e.attributes[0].primary = false;
        assert_eq!(compartments(&e, &Style::default(), &pal).divider, None);
        e.attributes = vec![Attribute { primary: true, ..column("id", "INTEGER") }];
        assert_eq!(compartments(&e, &Style::default(), &pal).divider, None);
    }

    #[test]
    fn divider_adds_height() {
        let mut e = table();
        let with = placed(&e, Style::default()).rect.h;
        e.attributes[0].primary = false;
        assert_eq!(with - placed(&e, Style::default()).rect.h, DIVIDER_GAP);
    }
}
