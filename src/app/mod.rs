mod bridge;
mod commands;
mod grid;
mod settings;
mod sync;

use crate::editor::{flags, Editor, Mods};
use crate::geom::Pt;
use crate::model::Project;
use crate::{AppWindow, Frame, Knob, MemberRow, Outline, Prim, RecentItem, TabItem, Theme, ToolItem, TreeRow};
use settings::Settings;
use slint::platform::Key;
use slint::{CloseRequestResponse, ComponentHandle, ModelRc, SharedString, VecModel, Weak};
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

pub type Shared = Rc<RefCell<App>>;

#[derive(Default)]
pub struct Models {
    prims: Rc<VecModel<Prim>>,
    outlines: Rc<VecModel<Outline>>,
    knobs: Rc<VecModel<Knob>>,
    tools: Rc<VecModel<ToolItem>>,
    tabs: Rc<VecModel<TabItem>>,
    tree: Rc<VecModel<TreeRow>>,
    attributes: Rc<VecModel<MemberRow>>,
    operations: Rc<VecModel<MemberRow>>,
    literals: Rc<VecModel<MemberRow>>,
    palette: Rc<VecModel<crate::Command>>,
    mini: Rc<VecModel<Frame>>,
    recent: Rc<VecModel<RecentItem>>,
}

pub struct App {
    pub editor: Editor,
    pub settings: Settings,
    pub ui: Weak<AppWindow>,
    models: Models,
    expanded: HashSet<String>,
    grid_step: f64,
    toast_serial: i32,
    space: bool,
    clipboard: Option<arboard::Clipboard>,
    bridge: Option<crate::ai::bridge::Server>,
}

fn is(text: &str, key: Key) -> bool {
    text == SharedString::from(key).as_str()
}

impl App {
    fn set_welcome(&self, on: bool) {
        if let Some(ui) = self.ui.upgrade() {
            ui.set_welcome(on);
            if !on {
                ui.invoke_focus_canvas();
            }
        }
    }

    fn refresh_recent(&self) {
        let items = self
            .settings
            .existing_recent()
            .into_iter()
            .map(|p| RecentItem {
                path: p.to_string_lossy().as_ref().into(),
                name: p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default().into(),
                folder: p.parent().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default().into(),
            })
            .collect();
        sync::sync_model(&self.models.recent, items);
    }

    fn open_palette(&mut self) {
        let items = commands::palette(self, "");
        self.models.palette.set_vec(items);
        if let Some(ui) = self.ui.upgrade() {
            ui.set_palette_current(0);
            ui.set_palette_open(true);
        }
    }

    fn key(&mut self, text: &str, mods: Mods, down: bool, canvas: bool) -> (bool, Option<&'static str>) {
        if self.editor.edit.is_some() {
            if down && is(text, Key::Escape) {
                self.editor.cancel_edit();
                return (true, None);
            }
            return (false, None);
        }
        if text == " " && canvas {
            self.space = down;
            self.editor.cursor = if down { crate::editor::Cursor::Grab } else { crate::editor::Cursor::Default };
            self.editor.mark(flags::OVERLAY);
            return (true, None);
        }
        if !down {
            return (false, None);
        }
        let ed = &mut self.editor;
        if mods.ctrl {
            let lower = text.to_lowercase();
            let id = match lower.as_str() {
                "z" if mods.shift => "redo",
                "z" => "undo",
                "y" => "redo",
                "s" if mods.shift => "save-as",
                "s" => "save",
                "o" if mods.shift => "add-operation",
                "o" => "open",
                "n" => "new",
                "e" => "export-png",
                "k" | "p" => "palette",
                "c" if mods.shift => "copy-image",
                "c" if canvas => "copy",
                "x" if canvas => "cut",
                "v" if canvas => "paste",
                "d" => "duplicate",
                "a" if mods.shift => "add-attribute",
                "a" if canvas => "select-all",
                "=" | "+" => "zoom-in",
                "-" => "zoom-out",
                "0" => "zoom-reset",
                "g" => "toggle-grid",
                "m" => "toggle-modern",
                "l" => "auto-layout",
                "b" => "toggle-left",
                "i" => "toggle-right",
                _ if is(text, Key::Delete) || is(text, Key::Backspace) => "delete-model",
                _ => return (false, None),
            };
            return (true, Some(id));
        }
        if !canvas {
            return (false, None);
        }
        let step = if mods.shift { 10.0 } else { 1.0 };
        if is(text, Key::Delete) || is(text, Key::Backspace) {
            ed.delete_selection(false);
        } else if is(text, Key::Escape) {
            if !ed.cancel_drag() {
                if ed.tool.is_some() {
                    ed.tool = None;
                    ed.mark(flags::TOOL | flags::OVERLAY);
                } else {
                    ed.select(Vec::new());
                }
            }
        } else if is(text, Key::Return) || is(text, Key::F2) {
            if let Some(id) = ed.selection.first().cloned() {
                ed.start_edit_view(&id, None);
            }
        } else if is(text, Key::LeftArrow) {
            ed.nudge(Pt::new(-step, 0.0));
        } else if is(text, Key::RightArrow) {
            ed.nudge(Pt::new(step, 0.0));
        } else if is(text, Key::UpArrow) {
            ed.nudge(Pt::new(0.0, -step));
        } else if is(text, Key::DownArrow) {
            ed.nudge(Pt::new(0.0, step));
        } else if text == "!" {
            ed.fit(true);
        } else if text == "v" || text == "V" {
            ed.tool = None;
            ed.mark(flags::TOOL | flags::OVERLAY);
        } else {
            return (false, None);
        }
        (true, None)
    }
}

pub fn run(file: Option<PathBuf>) -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    let settings = Settings::load();
    let shared: Shared = Rc::new(RefCell::new(App {
        editor: Editor::new(Project::new("Untitled"), None),
        settings,
        ui: ui.as_weak(),
        models: Models::default(),
        expanded: HashSet::new(),
        grid_step: 0.0,
        toast_serial: 0,
        space: false,
        clipboard: None,
        bridge: None,
    }));
    bridge::attach(&shared);
    {
        let mut app = shared.borrow_mut();
        let m = &app.models;
        ui.set_prims(ModelRc::from(m.prims.clone()));
        ui.set_outlines(ModelRc::from(m.outlines.clone()));
        ui.set_knobs(ModelRc::from(m.knobs.clone()));
        ui.set_tools(ModelRc::from(m.tools.clone()));
        ui.set_tabs(ModelRc::from(m.tabs.clone()));
        ui.set_tree(ModelRc::from(m.tree.clone()));
        ui.set_attributes(ModelRc::from(m.attributes.clone()));
        ui.set_operations(ModelRc::from(m.operations.clone()));
        ui.set_literals(ModelRc::from(m.literals.clone()));
        ui.set_palette_items(ModelRc::from(m.palette.clone()));
        ui.set_mini_nodes(ModelRc::from(m.mini.clone()));
        ui.set_recent(ModelRc::from(m.recent.clone()));
        ui.set_file_menu(ModelRc::new(VecModel::from(commands::file_menu())));
        ui.set_export_menu(ModelRc::new(VecModel::from(commands::export_menu())));
        ui.set_diagram_kinds(ModelRc::new(VecModel::from(commands::diagram_kinds())));
        ui.set_version(env!("CARGO_PKG_VERSION").into());
        ui.set_sql_types(ModelRc::new(VecModel::from(
            crate::model::er::SQL_TYPES.iter().map(|t| SharedString::from(*t)).collect::<Vec<_>>(),
        )));
        ui.set_select_icon(crate::editor::tools::SELECT_ICON.into());
        ui.global::<Theme>().set_mode(app.settings.theme);
        ui.set_show_grid(app.settings.grid);
        ui.set_show_minimap(app.settings.minimap);
        ui.set_compact_tools(app.settings.compact_tools);
        ui.set_left_open(app.settings.left_open);
        ui.set_right_open(app.settings.right_open);
        ui.set_left_size(app.settings.left_size.clamp(200.0, 560.0));
        ui.set_right_size(app.settings.right_size.clamp(260.0, 560.0));
        app.editor.snap = app.settings.snap;
        app.editor.grid = app.settings.grid;
        app.refresh_recent();
        ui.set_welcome(file.is_none());
        commands::apply_look(&mut app);
        let ai = app.settings.ai_access;
        commands::set_ai_access(&mut app, ai, false);
        ui.set_ai_command(bridge::claude_code_command().into());
        ui.set_ai_config(bridge::desktop_config().into());
        sync::push(&mut app);
    }
    if let Some(path) = &file {
        commands::open_path(&shared, path);
    }
    wire(&ui, &shared);
    let weak = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(50), move || {
        if let Some(ui) = weak.upgrade() {
            ui.invoke_focus_canvas();
        }
    });
    ui.run()?;
    let mut app = shared.borrow_mut();
    app.bridge = None;
    app.settings.minimap = ui.get_show_minimap();
    app.settings.compact_tools = ui.get_compact_tools();
    app.settings.left_open = ui.get_left_open();
    app.settings.right_open = ui.get_right_open();
    app.settings.left_size = ui.get_left_size();
    app.settings.right_size = ui.get_right_size();
    app.settings.save();
    Ok(())
}

fn with(shared: &Shared, f: impl FnOnce(&mut App)) {
    let mut app = shared.borrow_mut();
    f(&mut app);
    sync::push(&mut app);
}

fn wire(ui: &AppWindow, shared: &Shared) {
    let s = shared.clone();
    ui.on_command(move |id| commands::run(&s, &id));

    let s = shared.clone();
    ui.on_pointer(move |kind, button, x, y, shift, ctrl, alt| {
        with(&s, |app| {
            let p = Pt::new(x as f64, y as f64);
            let mods = Mods { shift, ctrl, alt };
            match kind {
                0 => app.editor.pointer_down(p, button as u8, mods, app.space),
                1 => app.editor.pointer_up(p),
                2 => app.editor.pointer_move(p, mods),
                4 => app.editor.pointer_leave(),
                _ => {
                    app.editor.cancel_drag();
                }
            }
        })
    });

    let s = shared.clone();
    ui.on_scrolled(move |dx, dy, x, y, ctrl, shift| {
        with(&s, |app| {
            let (dx, dy) = (dx as f64, dy as f64);
            if ctrl {
                app.editor.zoom_at(1.1f64.powf(dy / 40.0), Pt::new(x as f64, y as f64), false);
            } else if shift && dx == 0.0 {
                app.editor.pan_by(Pt::new(dy, 0.0));
            } else {
                app.editor.pan_by(Pt::new(dx, dy));
            }
        })
    });

    let s = shared.clone();
    ui.on_double(move |x, y| with(&s, |app| app.editor.double_click(Pt::new(x as f64, y as f64))));

    let s = shared.clone();
    ui.on_key(move |text, ctrl, shift, alt, down, canvas| {
        let (handled, pending) = {
            let mut app = s.borrow_mut();
            let result = app.key(&text, Mods { shift, ctrl, alt }, down, canvas);
            sync::push(&mut app);
            result
        };
        if let Some(id) = pending {
            commands::run(&s, id);
        }
        handled
    });

    let s = shared.clone();
    ui.on_edit_text(move |t| s.borrow_mut().editor.set_edit_text(t.into()));

    let s = shared.clone();
    ui.on_edit_commit(move || with(&s, |app| app.editor.commit_edit()));

    let s = shared.clone();
    ui.on_resized(move |w, h| with(&s, |app| app.editor.set_viewport_size(w as f64, h as f64)));

    let s = shared.clone();
    ui.on_theme_changed(move |_| with(&s, commands::apply_look));

    let s = shared.clone();
    ui.on_pick_tool(move |id| with(&s, |app| app.editor.set_tool(&id)));

    let s = shared.clone();
    ui.on_tree_activate(move |id, twice| {
        with(&s, |app| {
            let ed = &mut app.editor;
            if id == "project" {
                ed.select(Vec::new());
            } else if ed.project.diagram(&id).is_some() {
                ed.open_diagram(&id);
            } else if twice || ed.diagram().view_of(&id).is_some() {
                ed.place_element(&id);
            }
        })
    });

    let s = shared.clone();
    ui.on_tree_toggle(move |id| {
        with(&s, |app| {
            let id = id.to_string();
            if !app.expanded.remove(&id) {
                app.expanded.insert(id);
            }
            app.editor.mark(flags::MODEL);
        })
    });

    let s = shared.clone();
    ui.on_tree_place(move |id| with(&s, |app| app.editor.place_element(&id)));

    let s = shared.clone();
    ui.on_tree_remove(move |id, diagram| {
        with(&s, |app| {
            if diagram {
                app.editor.delete_diagram(&id);
            } else {
                app.editor.delete_elements(vec![id.to_string()]);
            }
        })
    });

    let s = shared.clone();
    ui.on_set_field(move |k, v| with(&s, |app| app.editor.set_field(&k, &v)));

    let s = shared.clone();
    ui.on_set_color(move |k, c| with(&s, |app| app.editor.set_field(&k, &crate::color::Color::from(c).hex())));

    let s = shared.clone();
    ui.on_add_member(move |k| with(&s, |app| app.editor.add_member(sync::member_kind(k))));

    let s = shared.clone();
    ui.on_set_member(move |k, i, t| with(&s, |app| app.editor.set_member(sync::member_kind(k), i as usize, &t)));

    let s = shared.clone();
    ui.on_remove_member(move |k, i| with(&s, |app| app.editor.remove_member(sync::member_kind(k), i as usize)));

    let s = shared.clone();
    ui.on_move_member(move |k, i, up| with(&s, |app| app.editor.move_member(sync::member_kind(k), i as usize, up)));

    let s = shared.clone();
    ui.on_toggle_member(move |k, i, f| with(&s, |app| app.editor.toggle_member(sync::member_kind(k), i as usize, &f)));

    let s = shared.clone();
    ui.on_pick_column(move |i| with(&s, |app| app.editor.inspect_column(usize::try_from(i).ok())));

    let s = shared.clone();
    ui.on_palette_query(move |q| {
        let app = s.borrow();
        let items = commands::palette(&app, &q);
        app.models.palette.set_vec(items);
    });

    let s = shared.clone();
    ui.on_open_recent(move |p| commands::open_path(&s, &PathBuf::from(p.as_str())));

    let s = shared.clone();
    ui.on_mini_jump(move |nx, ny| commands::jump(&s, nx as f64, ny as f64));

    let s = shared.clone();
    ui.window().on_close_requested(move || {
        if s.borrow().editor.dirty {
            commands::quit(&s);
            CloseRequestResponse::KeepWindowShown
        } else {
            CloseRequestResponse::HideWindow
        }
    });
}
