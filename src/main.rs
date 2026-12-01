#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

slint::include_modules!();

mod ai;
mod app;
mod color;
mod editor;
mod export;
mod geom;
mod io;
mod model;
mod render;
mod sql;

use std::path::PathBuf;

fn cli_export(args: &[String]) -> Result<(), String> {
    let [input, output, rest @ ..] = args else {
        return Err("usage: cxuml export <project> <output.png|jpg|svg|pdf|mdj|cxuml|sql|md|mmd> [diagram name] [sql dialect]".into());
    };
    let project = io::load(&PathBuf::from(input))?;
    let diagram = match rest.first() {
        Some(name) => project.diagrams.iter().find(|d| &d.name == name).ok_or(format!("no diagram named {name}"))?,
        None => project.diagrams.first().ok_or("project has no diagrams")?,
    };
    let out = PathBuf::from(output);
    let ext = out.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
    if ext == "sql" {
        let dialect = match rest.get(1) {
            Some(id) => sql::Dialect::from_id(id).ok_or(format!("unknown SQL dialect {id}"))?,
            None => sql::Dialect::Postgres,
        };
        return std::fs::write(&out, sql::export(&project, &diagram.id, dialect)).map_err(|e| e.to_string());
    }
    if ext == "md" {
        let diagrams: Vec<&model::Diagram> = if rest.is_empty() { project.diagrams.iter().collect() } else { vec![diagram] };
        return std::fs::write(&out, export::mermaid::export_markdown(&project, &diagrams)).map_err(|e| e.to_string());
    }
    if ext == "mmd" {
        return std::fs::write(&out, export::mermaid::export(&project, diagram)).map_err(|e| e.to_string());
    }
    if ext == "mdj" || ext == io::EXTENSION {
        return io::save(&project, &out);
    }
    let format = export::Format::ALL
        .into_iter()
        .find(|f| f.extension() == ext || (ext == "jpeg" && *f == export::Format::Jpeg))
        .ok_or(format!("unsupported format .{ext}"))?;
    export::write(&render::build(&project, diagram), format, &out)
}

fn cli_import_sql(args: &[String]) -> Result<(), String> {
    let [input, output, rest @ ..] = args else {
        return Err("usage: cxuml import-sql <schema.sql> <output.cxuml> [sql dialect]".into());
    };
    let dialect = match rest.first() {
        Some(id) => Some(sql::Dialect::from_id(id).ok_or(format!("unknown SQL dialect {id}"))?),
        None => None,
    };
    let text = std::fs::read_to_string(input).map_err(|e| format!("{input}: {e}"))?;
    let name = PathBuf::from(input).file_stem().map_or("Schema".into(), |s| s.to_string_lossy().into_owned());
    let mut project = model::Project::new(&name);
    let (imported, ids) = sql::import(&mut project, &text, dialect)?;

    let mut diagram = model::Diagram::new(model::DiagramKind::Er, &name);
    let mut views = std::collections::HashMap::new();
    for id in ids.iter().take(imported.tables) {
        let view = model::View::node(id, geom::Rect::new(0.0, 0.0, 1.0, 1.0));
        views.insert(id.clone(), view.id.clone());
        diagram.views.push(view);
    }
    let sizes = render::build(&project, &diagram).nodes;
    let columns = (imported.tables as f64).sqrt().ceil() as usize;
    let (mut x, mut y, mut row_height) = (40.0, 40.0, 0.0f64);
    for (i, view) in diagram.views.iter_mut().enumerate() {
        let size = sizes.iter().find(|n| n.view == view.id).map_or(geom::Rect::default(), |n| n.rect);
        if let Some(r) = view.rect_mut() {
            *r = geom::Rect::new(x, y, size.w, size.h);
        }
        row_height = row_height.max(size.h);
        x += size.w + 160.0;
        if (i + 1) % columns == 0 {
            (x, y, row_height) = (40.0, y + row_height + 120.0, 0.0);
        }
    }
    for id in &ids[imported.tables..] {
        let rel = &project.elements[id];
        let ends = rel.source.as_ref().zip(rel.target.as_ref()).and_then(|(s, t)| Some((views.get(s)?, views.get(t)?)));
        if let Some((source, target)) = ends {
            diagram.views.push(model::View::edge(id, source, target, model::LineStyle::Rectilinear));
        }
    }
    project.diagrams = vec![diagram];

    for warning in &imported.warnings {
        eprintln!("warning: {warning}");
    }
    println!("{} tables, {} relationships", imported.tables, imported.relationships);
    io::save(&project, &PathBuf::from(output))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("mcp") {
        ai::mcp::serve();
        return;
    }
    if args.first().map(String::as_str) == Some("export") {
        if let Err(e) = cli_export(&args[1..]) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if args.first().map(String::as_str) == Some("import-sql") {
        if let Err(e) = cli_import_sql(&args[1..]) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    let file = args.into_iter().find(|a| !a.is_empty() && !a.starts_with('-')).map(PathBuf::from);
    if let Err(e) = app::run(file) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
