use super::{sync, App, Shared};
use crate::editor::{flags, tools, Align};
use crate::export::{self, mermaid, Format};
use crate::geom::Pt;
use crate::model::{Diagram, DiagramKind, Project};
use crate::render;
use crate::sql::{self, Dialect};
use crate::{ai, io, Command, Theme};
use rfd::{AsyncFileDialog, AsyncMessageDialog, MessageButtons, MessageDialogResult};
use slint::ComponentHandle;
use std::path::{Path, PathBuf};

pub struct Cmd {
    pub id: &'static str,
    pub title: &'static str,
    pub keys: &'static str,
    pub group: &'static str,
}

const fn c(id: &'static str, title: &'static str, keys: &'static str, group: &'static str) -> Cmd {
    Cmd { id, title, keys, group }
}

pub const COMMANDS: &[Cmd] = &[
    c("new", "New Project", "Ctrl N", "File"),
    c("open", "Open…", "Ctrl O", "File"),
    c("import", "Import StarUML Project…", "", "File"),
    c("import-sql", "Import SQL…", "", "File"),
    c("save", "Save", "Ctrl S", "File"),
    c("save-as", "Save As…", "Ctrl Shift S", "File"),
    c("export-mdj", "Save as StarUML (.mdj)…", "", "File"),
    c("export-png", "Export Diagram as PNG…", "Ctrl E", "Export"),
    c("export-jpg", "Export Diagram as JPEG…", "", "Export"),
    c("export-svg", "Export Diagram as SVG…", "", "Export"),
    c("export-pdf", "Export Diagram as PDF…", "", "Export"),
    c("export-all", "Export All Diagrams as PNG…", "", "Export"),
    c("export-mermaid", "Export Diagram as Mermaid…", "", "Export"),
    c("export-all-mermaid", "Export All Diagrams as Mermaid…", "", "Export"),
    c("copy-image", "Copy Diagram as Image", "Ctrl Shift C", "Export"),
    c("export-sql-postgres", "Export SQL (PostgreSQL)…", "", "Export"),
    c("export-sql-mysql", "Export SQL (MySQL)…", "", "Export"),
    c("export-sql-sqlite", "Export SQL (SQLite)…", "", "Export"),
    c("export-sql-sqlserver", "Export SQL (SQL Server)…", "", "Export"),
    c("copy-sql", "Copy Diagram as SQL", "", "Export"),
    c("copy-mermaid", "Copy Diagram as Mermaid", "", "Export"),
    c("undo", "Undo", "Ctrl Z", "Edit"),
    c("redo", "Redo", "Ctrl Shift Z", "Edit"),
    c("cut", "Cut", "Ctrl X", "Edit"),
    c("copy", "Copy", "Ctrl C", "Edit"),
    c("paste", "Paste", "Ctrl V", "Edit"),
    c("duplicate", "Duplicate", "Ctrl D", "Edit"),
    c("delete", "Delete from Diagram", "Del", "Edit"),
    c("delete-model", "Delete from Model", "Ctrl Del", "Edit"),
    c("select-all", "Select All", "Ctrl A", "Edit"),
    c("rename", "Rename", "F2", "Edit"),
    c("add-attribute", "Add Attribute", "Ctrl Shift A", "Edit"),
    c("add-operation", "Add Operation", "Ctrl Shift O", "Edit"),
    c("add-foreign-key", "Add Foreign Key", "", "Edit"),
    c("make-junction", "Create Junction Table", "", "Edit"),
    c("auto-layout", "Auto Layout", "Ctrl L", "Arrange"),
    c("auto-size", "Fit Size to Content", "", "Arrange"),
    c("reset-routes", "Reset Line Routes", "", "Arrange"),
    c("align-left", "Align Left", "", "Arrange"),
    c("align-center", "Align Center", "", "Arrange"),
    c("align-right", "Align Right", "", "Arrange"),
    c("align-top", "Align Top", "", "Arrange"),
    c("align-middle", "Align Middle", "", "Arrange"),
    c("align-bottom", "Align Bottom", "", "Arrange"),
    c("distribute-h", "Distribute Horizontally", "", "Arrange"),
    c("distribute-v", "Distribute Vertically", "", "Arrange"),
    c("same-size", "Make Same Size", "", "Arrange"),
    c("zoom-in", "Zoom In", "Ctrl +", "View"),
    c("zoom-out", "Zoom Out", "Ctrl -", "View"),
    c("zoom-reset", "Actual Size", "Ctrl 0", "View"),
    c("zoom-fit", "Fit Diagram", "Shift 1", "View"),
    c("toggle-grid", "Toggle Grid", "Ctrl G", "View"),
    c("toggle-snap", "Toggle Snap to Grid", "", "View"),
    c("toggle-left", "Toggle Model Panel", "Ctrl B", "View"),
    c("toggle-right", "Toggle Inspector", "Ctrl I", "View"),
    c("theme-system", "Theme: System", "", "View"),
    c("theme-light", "Theme: Light", "", "View"),
    c("theme-dark", "Theme: Dark", "", "View"),
    c("toggle-modern", "Toggle Modern Canvas", "Ctrl M", "View"),
    c("delete-diagram", "Delete Current Diagram", "", "Diagram"),
    c("home", "Start Screen", "", "View"),
    c("connect-ai", "Connect Claude / AI Assistant", "", "File"),
];

const FILE_MENU: &[&str] = &[
    "new", "open", "import", "import-sql", "-", "save", "save-as", "export-mdj", "-", "undo", "redo", "-", "auto-layout", "reset-routes",
    "-", "toggle-modern", "theme-system", "theme-light", "theme-dark", "-", "connect-ai", "home",
];
const EXPORT_MENU: &[&str] = &["export-png", "export-jpg", "export-svg", "export-pdf", "export-mermaid", "-", "copy-image", "copy-sql", "copy-mermaid", "-", "export-sql-postgres", "export-sql-mysql", "export-sql-sqlite", "export-sql-sqlserver", "-", "export-all", "export-all-mermaid", "export-mdj"];

fn command(cmd: &Cmd) -> Command {
    Command { id: cmd.id.into(), title: cmd.title.into(), shortcut: cmd.keys.into(), group: cmd.group.into() }
}

pub fn menu(ids: &[&str]) -> Vec<Command> {
    ids.iter()
        .map(|id| match COMMANDS.iter().find(|c| c.id == *id) {
            Some(cmd) => command(cmd),
            None => Command { id: "-".into(), ..Default::default() },
        })
        .collect()
}

pub fn file_menu() -> Vec<Command> {
    menu(FILE_MENU)
}

pub fn export_menu() -> Vec<Command> {
    menu(EXPORT_MENU)
}

pub fn diagram_kinds() -> Vec<Command> {
    DiagramKind::ALL
        .iter()
        .enumerate()
        .map(|(i, k)| Command { id: format!("new-diagram:{i}").into(), title: k.label().into(), group: "Diagram".into(), ..Default::default() })
        .collect()
}

pub fn palette(app: &App, query: &str) -> Vec<Command> {
    let ed = &app.editor;
    let mut all: Vec<Command> = COMMANDS.iter().map(command).collect();
    all.extend(diagram_kinds().into_iter().map(|mut c| {
        c.title = format!("New {}", c.title).into();
        c
    }));
    all.extend(ed.project.diagrams.iter().map(|d| Command {
        id: format!("diagram:{}", d.id).into(),
        title: format!("Go to {}", d.name).into(),
        group: "Diagram".into(),
        ..Default::default()
    }));
    let (nodes, relations) = tools::palette(ed.diagram().kind);
    all.extend(nodes.iter().chain(relations).map(|t| Command {
        id: format!("tool:{}", t.id).into(),
        title: format!("Draw {}", t.label).into(),
        group: "Tool".into(),
        ..Default::default()
    }));
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    all.into_iter()
        .filter(|c| {
            let hay = format!("{} {}", c.title, c.group).to_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .collect()
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()
}

fn safe_name(s: &str) -> String {
    let cleaned: String = s.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' }).collect();
    let t = cleaned.trim();
    if t.is_empty() {
        "diagram".into()
    } else {
        t.into()
    }
}

fn start_dir(app: &App) -> Option<PathBuf> {
    app.editor
        .path
        .as_ref()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .or_else(|| app.settings.recent.first().and_then(|p| p.parent().map(Path::to_path_buf)))
        .or_else(dirs::document_dir)
}

fn dialog(app: &App) -> AsyncFileDialog {
    let mut d = AsyncFileDialog::new();
    if let Some(dir) = start_dir(app) {
        d = d.set_directory(dir);
    }
    d
}

pub fn open_path(shared: &Shared, path: &Path) {
    let result = io::load(path);
    let mut app = shared.borrow_mut();
    match result {
        Ok(project) => {
            let native = !io::is_staruml(path);
            app.editor.reset(project, native.then(|| path.to_path_buf()));
            app.settings.remember(path);
            app.refresh_recent();
            app.set_welcome(false);
            let msg = if native { format!("Opened {}", file_name(path)) } else { format!("Imported {} from StarUML", file_name(path)) };
            app.editor.notify(msg);
        }
        Err(e) => app.editor.notify(format!("Could not open: {e}")),
    }
    sync::push(&mut app);
}

async fn save_as(shared: &Shared, staruml: bool) -> bool {
    let (dialog, name) = {
        let app = shared.borrow();
        let ext = if staruml { "mdj" } else { io::EXTENSION };
        let name = format!("{}.{ext}", safe_name(&app.editor.project.name));
        let d = dialog(&app).set_file_name(&name);
        let d = if staruml { d.add_filter("StarUML Project", &["mdj"]) } else { d.add_filter("CxUML Project", &[io::EXTENSION]) };
        (d, name)
    };
    let Some(handle) = dialog.save_file().await else { return false };
    let mut path = handle.path().to_path_buf();
    if path.extension().is_none() {
        path.set_extension(Path::new(&name).extension().unwrap_or_default());
    }
    write_to(shared, &path, staruml)
}

fn write_to(shared: &Shared, path: &Path, staruml: bool) -> bool {
    let mut app = shared.borrow_mut();
    let result = io::save(&app.editor.project, path);
    let ok = result.is_ok();
    match result {
        Ok(()) if staruml => app.editor.notify(format!("Saved StarUML copy {}", file_name(path))),
        Ok(()) => {
            app.editor.path = Some(path.to_path_buf());
            app.editor.dirty = false;
            app.settings.remember(path);
            app.refresh_recent();
            app.editor.notify(format!("Saved {}", file_name(path)));
        }
        Err(e) => app.editor.notify(format!("Could not save: {e}")),
    }
    app.editor.mark(flags::MODEL);
    sync::push(&mut app);
    ok
}

async fn save(shared: &Shared) -> bool {
    let path = shared.borrow().editor.path.clone();
    match path {
        Some(p) => write_to(shared, &p, false),
        None => save_as(shared, false).await,
    }
}

pub async fn confirm_discard(shared: &Shared) -> bool {
    let (dirty, name) = {
        let app = shared.borrow();
        (app.editor.dirty, app.editor.project.name.clone())
    };
    if !dirty {
        return true;
    }
    let answer = AsyncMessageDialog::new()
        .set_title("Unsaved changes")
        .set_description(format!("Save the changes to “{name}” before continuing?"))
        .set_buttons(MessageButtons::YesNoCancel)
        .show()
        .await;
    match answer {
        MessageDialogResult::Yes => save(shared).await,
        MessageDialogResult::No => true,
        _ => false,
    }
}

async fn open_dialog(shared: &Shared, staruml_only: bool) {
    if !confirm_discard(shared).await {
        return;
    }
    let d = {
        let app = shared.borrow();
        let d = dialog(&app);
        if staruml_only {
            d.add_filter("StarUML Project", &["mdj"])
        } else {
            d.add_filter("UML Project", &[io::EXTENSION, "mdj"]).add_filter("All files", &["*"])
        }
    };
    if let Some(handle) = d.pick_file().await {
        open_path(shared, handle.path());
    }
}

async fn export_dialog(shared: &Shared, format: Format) {
    let (d, scene) = {
        let app = shared.borrow();
        let name = format!("{}.{}", safe_name(&app.editor.diagram().name), format.extension());
        let d = dialog(&app).set_file_name(&name).add_filter(format.label(), &[format.extension()]);
        (d, render::build(&app.editor.project, app.editor.diagram()))
    };
    let Some(handle) = d.save_file().await else { return };
    let mut path = handle.path().to_path_buf();
    if path.extension().is_none() {
        path.set_extension(format.extension());
    }
    let result = export::write(&scene, format, &path);
    let mut app = shared.borrow_mut();
    match result {
        Ok(()) => app.editor.notify(format!("Exported {}", file_name(&path))),
        Err(e) => app.editor.notify(format!("Export failed: {e}")),
    }
    sync::push(&mut app);
}

fn diagram_sql(app: &mut App, dialect: Dialect) -> Option<String> {
    let ed = &mut app.editor;
    if ed.diagram().kind != DiagramKind::Er {
        ed.notify("Open an ER diagram first");
        return None;
    }
    Some(sql::export(&ed.project, &ed.diagram, dialect))
}

async fn export_sql_dialog(shared: &Shared, dialect: Dialect) {
    let (name, text) = {
        let mut app = shared.borrow_mut();
        let Some(text) = diagram_sql(&mut app, dialect) else {
            sync::push(&mut app);
            return;
        };
        (app.editor.diagram().name.clone(), text)
    };
    save_text_dialog(shared, &name, "SQL", "sql", text).await;
}

async fn export_mermaid_dialog(shared: &Shared, all: bool) {
    let (name, text) = {
        let app = shared.borrow();
        let project = &app.editor.project;
        let diagrams: Vec<&Diagram> = if all { project.diagrams.iter().collect() } else { vec![app.editor.diagram()] };
        let name = if all { &project.name } else { &app.editor.diagram().name };
        (name.clone(), mermaid::export_markdown(project, &diagrams))
    };
    save_text_dialog(shared, &name, "Markdown", "md", text).await;
}

async fn save_text_dialog(shared: &Shared, name: &str, label: &str, extension: &str, text: String) {
    let suggested = format!("{}.{extension}", safe_name(name));
    let d = dialog(&shared.borrow()).set_file_name(&suggested).add_filter(label, &[extension]);
    let Some(handle) = d.save_file().await else { return };
    let mut path = handle.path().to_path_buf();
    if path.extension().is_none() {
        path.set_extension(extension);
    }
    let result = std::fs::write(&path, text);
    let mut app = shared.borrow_mut();
    match result {
        Ok(()) => app.editor.notify(format!("Exported {}", file_name(&path))),
        Err(e) => app.editor.notify(format!("Export failed: {e}")),
    }
    sync::push(&mut app);
}

async fn import_sql_dialog(shared: &Shared) {
    let d = dialog(&shared.borrow()).add_filter("SQL", &["sql"]).add_filter("All files", &["*"]);
    let Some(handle) = d.pick_file().await else { return };
    let path = handle.path();
    let sql = std::fs::read_to_string(path);
    let mut app = shared.borrow_mut();
    let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let result = sql.map_err(|e| e.to_string()).and_then(|sql| ai::tools::import_sql(&mut app.editor, &sql, None, &name));
    match result {
        Ok(imported) => {
            let mut msg = format!("Imported {} tables and {} relationships", imported.tables, imported.relationships);
            if let Some(first) = imported.warnings.first() {
                msg.push_str(&format!(" · {first}"));
            }
            app.set_welcome(false);
            app.editor.notify(msg);
        }
        Err(e) => app.editor.notify(format!("Could not import: {e}")),
    }
    sync::push(&mut app);
}

async fn export_all(shared: &Shared) {
    let d = dialog(&shared.borrow());
    let Some(folder) = d.pick_folder().await else { return };
    let mut app = shared.borrow_mut();
    let project = app.editor.project.clone();
    let mut count = 0;
    for diagram in &project.diagrams {
        let path = folder.path().join(format!("{}.png", safe_name(&diagram.name)));
        if export::write(&render::build(&project, diagram), Format::Png, &path).is_ok() {
            count += 1;
        }
    }
    app.editor.notify(format!("Exported {count} diagrams"));
    sync::push(&mut app);
}

fn copy_image(app: &mut App) {
    let scene = render::build(&app.editor.project, app.editor.diagram());
    let result = export::raster::rasterize(&scene, 2.0).and_then(|bmp| {
        let clip = match &mut app.clipboard {
            Some(c) => c,
            None => app.clipboard.insert(arboard::Clipboard::new().map_err(|e| e.to_string())?),
        };
        clip.set_image(arboard::ImageData { width: bmp.width as usize, height: bmp.height as usize, bytes: bmp.rgba.into() })
            .map_err(|e| e.to_string())
    });
    match result {
        Ok(()) => app.editor.notify("Diagram copied to clipboard"),
        Err(e) => app.editor.notify(format!("Could not copy: {e}")),
    }
}

pub fn apply_look(app: &mut App) {
    let dark = app.ui.upgrade().map(|ui| ui.global::<Theme>().get_dark()).unwrap_or(false);
    let look = render::Look { modern: app.settings.modern, dark };
    app.editor.set_look(look);
    if let Some(ui) = app.ui.upgrade() {
        ui.set_dark_sheet(look.modern && look.dark);
        ui.set_modern(look.modern);
    }
    app.grid_step = 0.0;
}

fn set_theme(app: &mut App, mode: i32) {
    app.settings.theme = mode;
    app.settings.save();
    if let Some(ui) = app.ui.upgrade() {
        ui.global::<Theme>().set_mode(mode);
    }
    apply_look(app);
}

pub fn run(shared: &Shared, id: &str) {
    let async_task = |fut: std::pin::Pin<Box<dyn std::future::Future<Output = ()>>>| {
        let _ = slint::spawn_local(fut);
    };
    if let Some(dialect) = id.strip_prefix("export-sql-").and_then(Dialect::from_id) {
        let s = shared.clone();
        async_task(Box::pin(async move { export_sql_dialog(&s, dialect).await }));
        return;
    }
    match id {
        "import-sql" => {
            let s = shared.clone();
            async_task(Box::pin(async move { import_sql_dialog(&s).await }));
            return;
        }
        "new" => {
            let s = shared.clone();
            async_task(Box::pin(async move {
                if confirm_discard(&s).await {
                    let mut app = s.borrow_mut();
                    app.editor.reset(Project::new("Untitled"), None);
                    app.set_welcome(false);
                    sync::push(&mut app);
                }
            }));
            return;
        }
        "open" | "import" => {
            let s = shared.clone();
            let only = id == "import";
            async_task(Box::pin(async move { open_dialog(&s, only).await }));
            return;
        }
        "save" => {
            let s = shared.clone();
            async_task(Box::pin(async move {
                save(&s).await;
            }));
            return;
        }
        "save-as" | "export-mdj" => {
            let s = shared.clone();
            let staruml = id == "export-mdj";
            async_task(Box::pin(async move {
                save_as(&s, staruml).await;
            }));
            return;
        }
        "export-png" | "export-jpg" | "export-svg" | "export-pdf" => {
            let format = match id {
                "export-jpg" => Format::Jpeg,
                "export-svg" => Format::Svg,
                "export-pdf" => Format::Pdf,
                _ => Format::Png,
            };
            let s = shared.clone();
            async_task(Box::pin(async move { export_dialog(&s, format).await }));
            return;
        }
        "export-all" => {
            let s = shared.clone();
            async_task(Box::pin(async move { export_all(&s).await }));
            return;
        }
        "export-mermaid" | "export-all-mermaid" => {
            let s = shared.clone();
            let all = id == "export-all-mermaid";
            async_task(Box::pin(async move { export_mermaid_dialog(&s, all).await }));
            return;
        }
        _ => {}
    }
    let mut app = shared.borrow_mut();
    let ed = &mut app.editor;
    match id {
        "undo" => ed.undo(),
        "redo" => ed.redo(),
        "cut" => ed.cut(),
        "copy" => {
            ed.copy();
        }
        "paste" => ed.paste(),
        "duplicate" => ed.duplicate(),
        "delete" => ed.delete_selection(false),
        "delete-model" => ed.delete_selection(true),
        "select-all" => ed.select_all(),
        "rename" => {
            if let Some(id) = ed.selection.first().cloned() {
                ed.start_edit_view(&id, None);
            }
        }
        "add-attribute" => ed.add_member(crate::model::MemberKind::Attribute),
        "add-operation" => ed.add_member(crate::model::MemberKind::Operation),
        "add-foreign-key" => ed.add_foreign_key(),
        "make-junction" => ed.make_junction(),
        "auto-layout" => ed.auto_layout(),
        "auto-size" => ed.auto_size(),
        "reset-routes" => ed.reset_routes(),
        "align-left" => ed.align(Align::Left),
        "align-center" => ed.align(Align::Center),
        "align-right" => ed.align(Align::Right),
        "align-top" => ed.align(Align::Top),
        "align-middle" => ed.align(Align::Middle),
        "align-bottom" => ed.align(Align::Bottom),
        "distribute-h" => ed.align(Align::SpreadX),
        "distribute-v" => ed.align(Align::SpreadY),
        "same-size" => {
            ed.align(Align::SameWidth);
            ed.align(Align::SameHeight);
        }
        "zoom-in" => {
            let c = ed.view.size * 0.5;
            ed.zoom_at(1.25, c, true);
        }
        "zoom-out" => {
            let c = ed.view.size * 0.5;
            ed.zoom_at(0.8, c, true);
        }
        "zoom-reset" => ed.zoom_to(1.0),
        "zoom-fit" => ed.fit(true),
        "toggle-grid" => {
            ed.grid = !ed.grid;
            app.settings.grid = app.editor.grid;
            app.settings.save();
            if let Some(ui) = app.ui.upgrade() {
                ui.set_show_grid(app.editor.grid);
            }
        }
        "toggle-snap" => {
            ed.snap = !ed.snap;
            let msg = if ed.snap { "Snap to grid on" } else { "Snap to grid off" };
            ed.notify(msg);
            app.settings.snap = app.editor.snap;
            app.settings.save();
        }
        "toggle-left" | "toggle-right" => {
            if let Some(ui) = app.ui.upgrade() {
                if id == "toggle-left" {
                    ui.set_left_open(!ui.get_left_open());
                } else {
                    ui.set_right_open(!ui.get_right_open());
                }
            }
        }
        "theme-system" => set_theme(&mut app, 0),
        "theme-light" => set_theme(&mut app, 1),
        "theme-dark" => set_theme(&mut app, 2),
        "toggle-modern" => {
            app.settings.modern = !app.settings.modern;
            app.settings.save();
            apply_look(&mut app);
            let msg = if app.settings.modern { "Modern canvas on · exports stay classic" } else { "Classic UML canvas" };
            app.editor.notify(msg);
        }
        "copy-image" => copy_image(&mut app),
        "copy-sql" => {
            if let Some(sql) = diagram_sql(&mut app, Dialect::Postgres) {
                copy_text(&mut app, &sql);
            }
        }
        "copy-mermaid" => {
            let text = format!("```mermaid\n{}```\n", mermaid::export(&ed.project, ed.diagram()));
            copy_text(&mut app, &text);
        }
        "delete-diagram" => {
            let id = ed.diagram.clone();
            ed.delete_diagram(&id);
        }
        "palette" => app.open_palette(),
        "connect-ai" => {
            if let Some(ui) = app.ui.upgrade() {
                ui.set_ai_open(true);
            }
        }
        "ai-on" => set_ai_access(&mut app, true, true),
        "ai-off" => set_ai_access(&mut app, false, true),
        "copy-ai-command" => copy_text(&mut app, &super::bridge::claude_code_command()),
        "copy-ai-config" => copy_text(&mut app, &super::bridge::desktop_config()),
        "home" => {
            app.refresh_recent();
            app.set_welcome(true);
        }
        other => {
            if let Some(d) = other.strip_prefix("diagram:") {
                ed.open_diagram(d);
            } else if let Some(d) = other.strip_prefix("close-tab:") {
                ed.close_tab(d);
            } else if let Some(i) = other.strip_prefix("new-diagram:").and_then(|i| i.parse::<usize>().ok()) {
                ed.new_diagram(DiagramKind::ALL[i.min(DiagramKind::ALL.len() - 1)]);
            } else if let Some(t) = other.strip_prefix("tool:") {
                ed.set_tool(t);
            }
        }
    }
    sync::push(&mut app);
}

pub fn quit(shared: &Shared) {
    let s = shared.clone();
    let _ = slint::spawn_local(async move {
        if confirm_discard(&s).await {
            let app = s.borrow();
            app.settings.save();
            let _ = slint::quit_event_loop();
        }
    });
}

pub fn jump(shared: &Shared, nx: f64, ny: f64) {
    let mut app = shared.borrow_mut();
    let world: Pt = sync::mini_to_world(&app, nx, ny);
    app.editor.center_on(world);
    app.editor.view.smooth = false;
    sync::push(&mut app);
}

fn copy_text(app: &mut App, text: &str) {
    let result = match &mut app.clipboard {
        Some(c) => Ok(c),
        None => arboard::Clipboard::new().map(|c| app.clipboard.insert(c)),
    }
    .and_then(|c| c.set_text(text));
    match result {
        Ok(()) => app.editor.notify("Copied to clipboard"),
        Err(e) => app.editor.notify(format!("Could not copy: {e}")),
    }
}

pub fn set_ai_access(app: &mut App, on: bool, announce: bool) {
    let result = super::bridge::enable(app, on);
    let live = app.bridge.is_some();
    if app.settings.ai_access != live {
        app.settings.ai_access = live;
        app.settings.save();
    }
    if let Some(ui) = app.ui.upgrade() {
        ui.set_ai_enabled(live);
    }
    if let Err(e) = result {
        app.editor.notify(format!("Could not start AI access: {e}"));
    } else if announce {
        app.editor.notify(if live { "AI assistants can now edit this window" } else { "AI access off" });
    }
}
