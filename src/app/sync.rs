use super::App;
use crate::editor::{flags, handles, tools, Drag};
use crate::geom::{Pt, Rect};
use crate::model::{er, text, Element, Geom, Kind, MemberKind, RefAction};
use crate::render::batch::{batch, Item};
use crate::render::path::PathData;
use crate::render::Scene;
use crate::{AppWindow, EditState, EndData, Frame, InspectorData, Knob, MemberRow, Outline, Prim, TabItem, ToolItem, TreeRow};
use slint::{Color as UiColor, Model, ModelRc, SharedString, VecModel};
use std::collections::HashSet;

const MINI_W: f64 = 160.0;
const MINI_H: f64 = 100.0;

fn none() -> Outline {
    Outline { kind: -1, ..Default::default() }
}

pub fn sync_model<T: Clone + PartialEq + 'static>(model: &VecModel<T>, items: Vec<T>) {
    let n = model.row_count();
    if items.len() * 2 < n {
        model.set_vec(items);
        return;
    }
    for (i, item) in items.iter().enumerate() {
        if i < n {
            if model.row_data(i).as_ref() != Some(item) {
                model.set_row_data(i, item.clone());
            }
        } else {
            model.push(item.clone());
        }
    }
    for i in (items.len()..n).rev() {
        model.remove(i);
    }
}

fn transparent() -> UiColor {
    UiColor::from_argb_u8(0, 0, 0, 0)
}

pub fn prims(scene: &Scene) -> Vec<Prim> {
    batch(scene)
        .into_iter()
        .map(|item| match item {
            Item::Fill { path, color } => {
                Prim { kind: 1, commands: path.svg().into(), fill: color.into(), stroke: transparent(), ..Default::default() }
            }
            Item::Stroke { path, stroke } => Prim {
                kind: 1,
                commands: path.svg().into(),
                fill: transparent(),
                stroke: stroke.color.into(),
                width: stroke.width as f32,
                ..Default::default()
            },
            Item::Text { rect, text, font, color } => Prim {
                kind: 2,
                x: (rect.x - 1.0) as f32,
                y: rect.y as f32,
                w: (rect.w + 8.0) as f32,
                h: rect.h as f32,
                text: text.into(),
                fill: color.into(),
                size: font.glyph() as f32,
                bold: font.bold,
                italic: font.italic,
                modern: font.modern,
                ..Default::default()
            },
        })
        .collect()
}

fn frame(r: Rect) -> Frame {
    Frame { x: r.x as f32, y: r.y as f32, w: r.w as f32, h: r.h as f32 }
}

fn rect_outline(r: Rect) -> Outline {
    Outline { kind: 0, x: r.x as f32, y: r.y as f32, w: r.w as f32, h: r.h as f32, commands: SharedString::new() }
}

fn line_outline(pts: &[Pt]) -> Outline {
    let b = Rect::bounding(pts).inflate(6.0);
    Outline {
        kind: 1,
        x: b.x as f32,
        y: b.y as f32,
        w: b.w as f32,
        h: b.h as f32,
        commands: PathData::polyline(pts).svg().into(),
    }
}

fn outline_of(app: &App, id: &str) -> Option<Outline> {
    let ed = &app.editor;
    ed.node_hit(id).map(|n| rect_outline(n.rect)).or_else(|| ed.edge_hit(id).map(|e| line_outline(&e.points)))
}

pub fn mini_frame(app: &App) -> (Rect, f64) {
    let ed = &app.editor;
    let b = ed.scene.bounds.union(&ed.view.visible()).inflate(20.0);
    let k = (b.w / MINI_W).max(b.h / MINI_H).max(1e-6);
    (b, k)
}

fn mini(app: &App, r: Rect) -> Frame {
    let (b, k) = mini_frame(app);
    let ox = (MINI_W - b.w / k) / 2.0;
    let oy = (MINI_H - b.h / k) / 2.0;
    Frame {
        x: ((ox + (r.x - b.x) / k) / MINI_W) as f32,
        y: ((oy + (r.y - b.y) / k) / MINI_H) as f32,
        w: (r.w / k / MINI_W) as f32,
        h: (r.h / k / MINI_H) as f32,
    }
}

pub fn mini_to_world(app: &App, nx: f64, ny: f64) -> Pt {
    let (b, k) = mini_frame(app);
    let ox = (MINI_W - b.w / k) / 2.0;
    let oy = (MINI_H - b.h / k) / 2.0;
    Pt::new(b.x + (nx * MINI_W - ox) * k, b.y + (ny * MINI_H - oy) * k)
}

fn overlay(app: &App, ui: &AppWindow) {
    let ed = &app.editor;
    let outlines: Vec<Outline> = ed.selection.iter().filter_map(|id| outline_of(app, id)).collect();
    sync_model(&app.models.outlines, outlines);
    let mut knobs = Vec::new();
    if let [id] = ed.selection.as_slice() {
        if let Some(n) = ed.node_hit(id) {
            knobs.extend(handles(&n.rect).iter().map(|(_, p)| Knob { x: p.x as f32, y: p.y as f32, kind: 0 }));
        } else if let Some(e) = ed.edge_hit(id).filter(|_| !ed.element_of(id).is_some_and(|el| el.kind.is_message())) {
            let n = e.points.len();
            knobs.extend(e.points.iter().skip(1).take(n.saturating_sub(2)).map(|p| Knob { x: p.x as f32, y: p.y as f32, kind: 1 }));
        }
    }
    sync_model(&app.models.knobs, knobs);
    let busy = !matches!(ed.drag, Drag::None);
    let hover = ed
        .hover
        .as_ref()
        .filter(|h| !ed.selection.contains(h) && !busy && ed.tool.is_none())
        .and_then(|h| outline_of(app, h))
        .unwrap_or_else(none);
    ui.set_hover(hover);
    let target = ed.drop_target().and_then(|t| ed.node_hit(t)).map(|n| rect_outline(n.rect)).unwrap_or_else(none);
    ui.set_target(target);
    let preview = ed
        .preview_line()
        .map(|(a, b)| {
            let mut o = line_outline(&[a, b]);
            o.kind = 1;
            o
        })
        .unwrap_or_else(none);
    ui.set_preview(preview);
    match ed.preview_rect() {
        Some((r, create)) => {
            ui.set_band(frame(r));
            ui.set_band_kind(if create { 2 } else { 1 });
        }
        None => ui.set_band_kind(0),
    }
    ui.set_cursor(ed.cursor as i32);
}

fn view(app: &mut App, ui: &AppWindow) {
    let v = app.editor.view;
    ui.set_zoom(v.zoom as f32);
    ui.set_pan_x(v.pan.x as f32);
    ui.set_pan_y(v.pan.y as f32);
    ui.set_smooth(v.smooth);
    ui.set_zoom_label(format!("{}%", (v.zoom * 100.0).round()).into());
    let mut step = 20.0 * v.zoom;
    while step < 12.0 {
        step *= 5.0;
    }
    let step = step.round().max(4.0);
    if (step - app.grid_step).abs() > 0.5 {
        app.grid_step = step;
        ui.set_grid(super::grid::tile(step as u32, app.editor.look.modern && app.editor.look.dark));
        ui.set_grid_step(step as f32);
    }
    ui.set_mini_view(mini(app, v.visible()));
    let nodes: Vec<Frame> = app.editor.scene.nodes.iter().map(|n| mini(app, n.rect)).collect();
    sync_model(&app.models.mini, nodes);
}

fn tools_model(app: &App, ui: &AppWindow) {
    let (nodes, relations) = tools::palette(app.editor.diagram().kind);
    let item = |t: &tools::Tool| ToolItem { id: t.id.into(), label: t.label.into(), icon: t.icon.into(), relation: t.kind.is_relation() };
    let sep = ToolItem { id: "-".into(), ..Default::default() };
    let items: Vec<ToolItem> = nodes.iter().map(item).chain(std::iter::once(sep)).chain(relations.iter().map(item)).collect();
    sync_model(&app.models.tools, items);
    ui.set_current_tool(app.editor.tool.map(|t| t.id).unwrap_or("").into());
}

fn tree(app: &App) -> Vec<TreeRow> {
    let ed = &app.editor;
    let selected: HashSet<&str> =
        ed.selection.iter().filter_map(|id| ed.diagram().view(id)).map(|v| v.element.as_str()).collect();
    let mut rows = Vec::new();
    rows.push(TreeRow {
        id: "project".into(),
        label: ed.project.name.as_str().into(),
        detail: "Project".into(),
        icon: "M3 8h18v12H3zM3 8V5h7l1 3".into(),
        depth: 0,
        ..Default::default()
    });
    add_children(app, None, 1, &selected, &mut rows);
    rows
}

fn add_children(app: &App, owner: Option<&str>, depth: i32, selected: &HashSet<&str>, rows: &mut Vec<TreeRow>) {
    let ed = &app.editor;
    for d in ed.project.diagrams.iter().filter(|d| d.owner.as_deref() == owner) {
        rows.push(TreeRow {
            id: d.id.as_str().into(),
            label: d.name.as_str().into(),
            detail: d.kind.label().trim_end_matches(" Diagram").into(),
            icon: tools::diagram_icon(d.kind).into(),
            depth,
            diagram: true,
            active: d.id == ed.diagram,
            ..Default::default()
        });
    }
    let mut elements: Vec<&Element> =
        ed.project.elements.values().filter(|e| e.owner.as_deref() == owner && e.kind.in_explorer()).collect();
    elements.sort_by_key(|e| (e.kind != Kind::Package, e.name.to_lowercase()));
    for e in elements {
        let expandable = e.kind == Kind::Package
            && (ed.project.elements.values().any(|c| c.owner.as_deref() == Some(&e.id) && c.kind.in_explorer())
                || ed.project.diagrams.iter().any(|d| d.owner.as_deref() == Some(&e.id)));
        let expanded = expandable && app.expanded.contains(&e.id);
        rows.push(TreeRow {
            id: e.id.as_str().into(),
            label: e.display_name().into(),
            detail: e.kind.label().into(),
            icon: tools::icon_for(e.kind).into(),
            depth,
            expandable,
            expanded,
            selected: selected.contains(e.id.as_str()),
            ..Default::default()
        });
        if expanded {
            add_children(app, Some(&e.id), depth + 1, selected, rows);
        }
    }
}

fn members(e: Option<&Element>) -> [Vec<MemberRow>; 3] {
    let Some(e) = e else { return Default::default() };
    let attrs = e
        .attributes
        .iter()
        .map(|a| MemberRow {
            text: match e.kind {
                Kind::Object => text::format_slot(a),
                k if k.is_table() => text::format_column_full(a),
                _ => text::format_attribute(a, true),
            }
            .into(),
            first: if e.kind.is_table() { a.primary } else { a.is_static },
            second: a.foreign,
            third: a.unique,
            fourth: a.nullable,
        })
        .collect();
    let ops = e
        .operations
        .iter()
        .map(|o| MemberRow { text: text::format_operation(o, true, true).into(), first: o.is_static, second: o.is_abstract, ..Default::default() })
        .collect();
    let lits = e.literals.iter().map(|l| MemberRow { text: l.as_str().into(), ..Default::default() }).collect();
    [attrs, ops, lits]
}

fn end_data(app: &App, e: &Element, i: usize) -> EndData {
    let end = &e.ends[i];
    let other = if i == 0 { &e.source } else { &e.target };
    let name = other.as_ref().and_then(|id| app.editor.project.element(id)).map(|x| x.display_name()).unwrap_or_default();
    EndData {
        label: format!("{} · {name}", if i == 0 { "Source" } else { "Target" }).into(),
        name: end.name.as_str().into(),
        multiplicity: end.multiplicity.as_str().into(),
        navigable: end.navigable as i32,
        aggregation: end.aggregation as i32,
        visibility: end.visibility.index() as i32,
        cardinality: er::Cardinality::parse(&end.multiplicity).index() as i32,
    }
}

fn inspector(app: &App, ui: &AppWindow) {
    let ed = &app.editor;
    let d = ed.diagram();
    let mut data = InspectorData {
        diagram_name: d.name.as_str().into(),
        diagram_kind: d.kind.label().into(),
        project_name: ed.project.name.as_str().into(),
        elements: ed.project.elements.values().filter(|e| e.kind.in_explorer()).count() as i32,
        views: d.views.len() as i32,
        icon: tools::diagram_icon(d.kind).into(),
        count: ed.selection.len() as i32,
        font_size: 13.0,
        fill: UiColor::from_rgb_u8(255, 255, 255),
        line: UiColor::from_rgb_u8(0, 0, 0),
        text: UiColor::from_rgb_u8(0, 0, 0),
        ..Default::default()
    };
    let view = ed.primary();
    let element = view.and_then(|v| ed.project.element(&v.element));
    if let Some(v) = view {
        data.font_size = v.style.font_size as f32;
        data.fill = v.style.fill().into();
        data.line = v.style.line().into();
        data.text = v.style.text().into();
        data.show_attributes = v.style.show_attributes;
        data.show_operations = v.style.show_operations;
        data.show_visibility = v.style.show_visibility;
        data.show_signature = v.style.show_signature;
        data.keys_only = v.style.keys_only;
        data.icon_style = v.style.icon;
        data.hidden = v.style.hidden.len() as i32;
        if let Geom::Edge { line, .. } = &v.geom {
            data.line_style = *line as i32;
        }
    }
    data.mode = match (ed.selection.len(), view) {
        (0, _) | (_, None) => 0,
        (1, Some(v)) if v.is_edge() => 2,
        (1, _) => 1,
        _ => 3,
    };
    if let (Some(e), 1 | 2) = (element, data.mode) {
        data.kind = e.kind.label().into();
        data.icon = tools::icon_for(e.kind).into();
        data.named = e.kind != Kind::NoteLink && (e.kind.has_name() || e.kind.is_relation());
        data.name = e.name.as_str().into();
        data.stereotype = e.stereotype.as_str().into();
        data.visibility = e.visibility.index() as i32;
        data.r#abstract = e.is_abstract;
        data.documentation = e.documentation.as_str().into();
        data.classifier = e.kind.has_members() || matches!(e.kind, Kind::Component | Kind::UseCase | Kind::Actor);
        data.attributes = matches!(e.kind, Kind::Class | Kind::Interface | Kind::DataType | Kind::Object | Kind::Entity | Kind::DbView | Kind::Enumeration);
        data.operations = matches!(e.kind, Kind::Class | Kind::Interface | Kind::DataType | Kind::Enumeration);
        data.literals = e.kind == Kind::Enumeration;
        data.entity = e.kind.is_table();
        data.object = e.kind == Kind::Object;
        data.interface = e.kind == Kind::Interface;
        data.edge = data.mode == 2;
        data.ends = matches!(e.kind, Kind::Association | Kind::Link | Kind::CommunicationPath | Kind::Relationship);
        if data.ends {
            ui.set_end0(end_data(app, e, 0));
            ui.set_end1(end_data(app, e, 1));
        }
        if e.kind == Kind::Relationship {
            data.relationship = true;
            data.identifying = e.identifying;
            data.on_delete = RefAction::ALL.iter().position(|a| *a == e.on_delete).unwrap_or(0) as i32;
            data.on_update = RefAction::ALL.iter().position(|a| *a == e.on_update).unwrap_or(0) as i32;
            data.both_many = e.ends.iter().all(|end| er::Cardinality::parse(&end.multiplicity).is_many());
        }
        data.column = -1;
        if let (true, Some(i)) = (e.kind.is_table() && data.mode == 1, app.editor.inspected_column) {
            if let Some(a) = e.attributes.get(i) {
                data.column = i as i32;
                data.column_name = a.name.as_str().into();
                data.column_type = a.ty.as_str().into();
                data.column_type_index = er::SQL_TYPES.iter().position(|t| t.eq_ignore_ascii_case(&a.ty)).map_or(-1, |p| p as i32);
                data.column_default = a.default.as_str().into();
                data.column_comment = a.comment.as_str().into();
                data.column_auto_increment = a.auto_increment;
                let options = app.editor.reference_options();
                data.column_reference = a.reference.as_ref().and_then(|r| options.iter().position(|(id, _)| id == r)).map_or(0, |p| p as i32 + 1);
            }
        }
    }
    let [a, o, l] = members(element.filter(|_| data.mode == 1));
    sync_model(&app.models.attributes, a);
    sync_model(&app.models.operations, o);
    sync_model(&app.models.literals, l);
    let references = ["None".to_string()].into_iter().chain(app.editor.reference_options().into_iter().map(|(_, name)| name));
    ui.set_references(ModelRc::new(VecModel::from(references.map(SharedString::from).collect::<Vec<_>>())));
    ui.set_inspector(data);
}

fn chrome(app: &App, ui: &AppWindow) {
    let ed = &app.editor;
    let title = if ed.dirty { format!("• {}", ed.title()) } else { ed.title() };
    ui.set_window_title(title.into());
    ui.set_project_name(ed.project.name.as_str().into());
    ui.set_dirty(ed.dirty);
    ui.set_can_undo(ed.can_undo());
    ui.set_can_redo(ed.can_redo());
    let tabs: Vec<TabItem> = ed
        .tabs
        .iter()
        .filter_map(|id| ed.project.diagram(id))
        .map(|d| TabItem { id: d.id.as_str().into(), name: d.name.as_str().into(), icon: tools::diagram_icon(d.kind).into() })
        .collect();
    sync_model(&app.models.tabs, tabs);
    ui.set_active_tab(ed.diagram.as_str().into());
    sync_model(&app.models.tree, tree(app));
}

fn edit(app: &App, ui: &AppWindow) {
    let ed = &app.editor;
    let state = match &ed.edit {
        Some(e) => EditState {
            active: true,
            x: e.rect.x as f32,
            y: e.rect.y as f32,
            w: e.rect.w as f32,
            h: e.rect.h as f32,
            text: e.text.as_str().into(),
            multiline: e.multiline,
            size: e.font as f32,
            serial: ed.edit_serial,
        },
        None => EditState { serial: ed.edit_serial, ..Default::default() },
    };
    ui.set_edit(state);
}

pub fn push(app: &mut App) {
    let Some(ui) = app.ui.upgrade() else { return };
    let changes = app.editor.take_changes();
    if changes == 0 && app.editor.status.is_none() {
        return;
    }
    if changes & flags::SCENE != 0 {
        let items = prims(&app.editor.scene);
        sync_model(&app.models.prims, items);
        ui.set_frame(frame(app.editor.scene.bounds.inflate(40.0)));
    }
    if changes & (flags::SCENE | flags::VIEW) != 0 {
        view(app, &ui);
    }
    if changes & (flags::OVERLAY | flags::SELECTION | flags::SCENE) != 0 {
        overlay(app, &ui);
    }
    if changes & (flags::SELECTION | flags::MODEL) != 0 {
        inspector(app, &ui);
        chrome(app, &ui);
    }
    if changes & (flags::TOOL | flags::MODEL) != 0 {
        tools_model(app, &ui);
    }
    if changes & flags::EDIT != 0 {
        edit(app, &ui);
    }
    if let Some(msg) = app.editor.status.take() {
        app.toast_serial += 1;
        ui.set_toast(msg.into());
        ui.set_toast_serial(app.toast_serial);
    }
}

pub fn member_kind(i: i32) -> MemberKind {
    match i {
        1 => MemberKind::Operation,
        2 => MemberKind::Literal,
        _ => MemberKind::Attribute,
    }
}
