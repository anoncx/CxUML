use super::{Dialect, Imported};
use crate::model::{new_id, Attribute, Element, Id, Index, Kind, Project, RefAction};
use sqlparser::ast::{
    AlterTableOperation, ColumnDef, ColumnOption, CommentDef, CommentObject, CreateIndex, CreateTable,
    CreateTableOptions, CreateView, Expr, ForeignKeyConstraint, GeneratedAs, IndexColumn, ObjectName,
    ReferentialAction, SelectItem, SetExpr, SqlOption, Statement, TableConstraint,
};
use sqlparser::dialect::{self, GenericDialect};
use sqlparser::parser::Parser;

struct PendingKey {
    child: String,
    name: String,
    columns: Vec<String>,
    parent: String,
    parent_columns: Vec<String>,
    on_delete: RefAction,
    on_update: RefAction,
}

pub(super) fn parser_dialect(dialect: Dialect) -> Box<dyn dialect::Dialect> {
    match dialect {
        Dialect::Postgres => Box::new(dialect::PostgreSqlDialect {}),
        Dialect::MySql => Box::new(dialect::MySqlDialect {}),
        Dialect::Sqlite => Box::new(dialect::SQLiteDialect {}),
        Dialect::SqlServer => Box::new(dialect::MsSqlDialect {}),
    }
}

fn parse(sql: &str, dialect: Option<Dialect>) -> Result<Vec<Statement>, String> {
    if let Some(dialect) = dialect {
        return Parser::parse_sql(parser_dialect(dialect).as_ref(), sql).map_err(|e| e.to_string());
    }
    let mut last = String::new();
    for dialect in Dialect::ALL {
        match Parser::parse_sql(parser_dialect(dialect).as_ref(), sql) {
            Ok(statements) => return Ok(statements),
            Err(e) => last = e.to_string(),
        }
    }
    match Parser::parse_sql(&GenericDialect {}, sql) {
        Ok(statements) => Ok(statements),
        Err(e) => Err(format!("{e} (also failed as {})", last)),
    }
}

fn last_name(name: &ObjectName) -> String {
    name.0.last().and_then(|p| p.as_ident()).map(|i| i.value.clone()).unwrap_or_default()
}

fn index_column_name(column: &IndexColumn) -> Option<String> {
    match &column.column.expr {
        Expr::Identifier(i) => Some(i.value.clone()),
        Expr::CompoundIdentifier(parts) => parts.last().map(|i| i.value.clone()),
        _ => None,
    }
}

fn ref_action(action: &Option<ReferentialAction>) -> RefAction {
    match action {
        Some(ReferentialAction::Restrict) => RefAction::Restrict,
        Some(ReferentialAction::Cascade) => RefAction::Cascade,
        Some(ReferentialAction::SetNull) => RefAction::SetNull,
        Some(ReferentialAction::SetDefault) => RefAction::SetDefault,
        _ => RefAction::NoAction,
    }
}

fn is_auto_increment_token(text: &str) -> bool {
    let text = text.to_ascii_uppercase();
    text.contains("AUTO_INCREMENT") || text.contains("AUTOINCREMENT")
}

fn is_serial(ty: &str) -> bool {
    matches!(ty.to_ascii_uppercase().as_str(), "SERIAL" | "BIGSERIAL" | "SMALLSERIAL")
}

fn summary(statement: &Statement) -> String {
    let text = statement.to_string();
    let text: String = text.chars().take(50).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn column(def: &ColumnDef, table: &str, keys: &mut Vec<PendingKey>) -> Attribute {
    let ty = def.data_type.to_string();
    let mut attribute = Attribute {
        id: new_id(),
        name: def.name.value.clone(),
        auto_increment: is_serial(&ty),
        ty,
        nullable: true,
        ..Default::default()
    };
    for option in &def.options {
        match &option.option {
            ColumnOption::NotNull => attribute.nullable = false,
            ColumnOption::Null => attribute.nullable = true,
            ColumnOption::Default(expr) if expr.to_string() != "NULL" => attribute.default = expr.to_string(),
            ColumnOption::PrimaryKey(_) => attribute.primary = true,
            ColumnOption::Unique(_) => attribute.unique = true,
            ColumnOption::Comment(text) => attribute.comment = text.clone(),
            ColumnOption::Identity(_) => attribute.auto_increment = true,
            ColumnOption::Generated { generated_as, generation_expr: None, .. }
                if *generated_as != GeneratedAs::ExpStored =>
            {
                attribute.auto_increment = true;
            }
            ColumnOption::DialectSpecific(tokens) => {
                let text: Vec<_> = tokens.iter().map(ToString::to_string).collect();
                attribute.auto_increment |= is_auto_increment_token(&text.join(" "));
            }
            ColumnOption::ForeignKey(fk) => {
                keys.push(pending_key(table, option.name.as_ref().map(|n| n.value.clone()), fk, &[&attribute.name]));
            }
            _ => {}
        }
    }
    attribute.nullable &= !attribute.primary;
    attribute
}

fn pending_key(child: &str, name: Option<String>, fk: &ForeignKeyConstraint, own: &[&str]) -> PendingKey {
    let columns: Vec<String> = if fk.columns.is_empty() {
        own.iter().map(|c| c.to_string()).collect()
    } else {
        fk.columns.iter().map(|c| c.value.clone()).collect()
    };
    PendingKey {
        child: child.to_string(),
        name: name.or_else(|| fk.name.as_ref().map(|n| n.value.clone())).unwrap_or_default(),
        columns,
        parent: last_name(&fk.foreign_table),
        parent_columns: fk.referred_columns.iter().map(|c| c.value.clone()).collect(),
        on_delete: ref_action(&fk.on_delete),
        on_update: ref_action(&fk.on_update),
    }
}

fn find_column<'a>(table: &'a mut Element, name: &str) -> Option<&'a mut Attribute> {
    table.attributes.iter_mut().find(|a| a.name.eq_ignore_ascii_case(name))
}

fn add_index(table: &mut Element, name: &str, columns: &[String], unique: bool, warnings: &mut Vec<String>) {
    let ids: Vec<Id> = columns
        .iter()
        .filter_map(|c| table.attributes.iter().find(|a| a.name.eq_ignore_ascii_case(c)).map(|a| a.id.clone()))
        .collect();
    if ids.len() != columns.len() {
        warnings.push(format!("index {name} on {}: unknown column, skipped", table.name));
        return;
    }
    if unique && columns.len() == 1 {
        if let Some(column) = find_column(table, &columns[0]) {
            column.unique = true;
        }
        return;
    }
    let name = if name.is_empty() { format!("idx_{}_{}", table.name, columns.join("_")) } else { name.to_string() };
    table.indexes.push(Index { id: new_id(), name, columns: ids, unique });
}

fn apply_constraints(
    table: &mut Element,
    constraints: &[TableConstraint],
    keys: &mut Vec<PendingKey>,
    warnings: &mut Vec<String>,
) {
    for constraint in constraints {
        match constraint {
            TableConstraint::PrimaryKey(pk) => {
                for name in pk.columns.iter().filter_map(index_column_name) {
                    if let Some(column) = find_column(table, &name) {
                        column.primary = true;
                        column.nullable = false;
                    }
                }
            }
            TableConstraint::Unique(u) => {
                let names: Vec<_> = u.columns.iter().filter_map(index_column_name).collect();
                let name = u.name.as_ref().or(u.index_name.as_ref()).map(|n| n.value.clone()).unwrap_or_default();
                add_index(table, &name, &names, true, warnings);
            }
            TableConstraint::Index(index) => {
                let names: Vec<_> = index.columns.iter().filter_map(index_column_name).collect();
                let name = index.name.as_ref().map(|n| n.value.clone()).unwrap_or_default();
                add_index(table, &name, &names, false, warnings);
            }
            TableConstraint::ForeignKey(fk) => keys.push(pending_key(&table.name, None, fk, &[])),
            _ => {}
        }
    }
}

fn find_table<'a>(project: &'a Project, name: &str) -> Option<&'a Element> {
    project.elements.values().find(|e| e.kind.is_table() && e.name.eq_ignore_ascii_case(name))
}

fn table_for(project: &mut Project, kind: Kind, name: &str) -> Id {
    if let Some(existing) = find_table(project, name) {
        return existing.id.clone();
    }
    let mut element = Element::new(kind);
    element.name = name.to_string();
    project.add(element)
}

fn import_table(
    project: &mut Project,
    create: &CreateTable,
    keys: &mut Vec<PendingKey>,
    warnings: &mut Vec<String>,
) -> Id {
    let name = last_name(&create.name);
    let id = table_for(project, Kind::Entity, &name);
    let Some(table) = project.element_mut(&id) else { return id };
    let old = std::mem::take(&mut table.attributes);
    table.attributes = create.columns.iter().map(|def| column(def, &name, keys)).collect();
    for column in &mut table.attributes {
        if let Some(previous) = old.iter().find(|o| o.name == column.name) {
            column.id = previous.id.clone();
        }
    }
    table.indexes.clear();
    apply_constraints(table, &create.constraints, keys, warnings);
    let options = match &create.table_options {
        CreateTableOptions::Plain(options) | CreateTableOptions::With(options) => options.as_slice(),
        _ => &[],
    };
    let option_comment = options.iter().find_map(|o| match o {
        SqlOption::Comment(comment) => Some(comment),
        _ => None,
    });
    if let Some(CommentDef::WithEq(text) | CommentDef::WithoutEq(text)) = create.comment.as_ref().or(option_comment) {
        table.documentation = text.clone();
    }
    id
}

fn import_view(project: &mut Project, create: &CreateView) -> Id {
    let name = last_name(&create.name);
    let id = table_for(project, Kind::DbView, &name);
    let mut names: Vec<String> = create.columns.iter().map(|c| c.name.value.clone()).collect();
    if names.is_empty() {
        if let SetExpr::Select(select) = create.query.body.as_ref() {
            names = select
                .projection
                .iter()
                .filter_map(|item| match item {
                    SelectItem::ExprWithAlias { alias, .. } => Some(alias.value.clone()),
                    SelectItem::UnnamedExpr(Expr::Identifier(i)) => Some(i.value.clone()),
                    SelectItem::UnnamedExpr(Expr::CompoundIdentifier(parts)) => parts.last().map(|i| i.value.clone()),
                    _ => None,
                })
                .collect();
        }
    }
    if let Some(view) = project.element_mut(&id) {
        view.documentation = create.query.to_string();
        view.attributes =
            names.into_iter().map(|name| Attribute { id: new_id(), name, ..Default::default() }).collect();
    }
    id
}

fn import_later(
    project: &mut Project,
    statement: &Statement,
    keys: &mut Vec<PendingKey>,
    warnings: &mut Vec<String>,
) -> bool {
    match statement {
        Statement::AlterTable(alter) => {
            let table = last_name(&alter.name);
            for operation in &alter.operations {
                if let AlterTableOperation::AddConstraint { constraint: TableConstraint::ForeignKey(fk), .. } =
                    operation
                {
                    keys.push(pending_key(&table, None, fk, &[]));
                }
            }
        }
        Statement::CreateIndex(CreateIndex { name, table_name, columns, unique, .. }) => {
            let table = last_name(table_name);
            let names: Vec<_> = columns.iter().filter_map(index_column_name).collect();
            let name = name.as_ref().map(last_name).unwrap_or_default();
            let id = find_table(project, &table).map(|t| t.id.clone());
            match id.and_then(|id| project.element_mut(&id)) {
                Some(element) => add_index(element, &name, &names, *unique, warnings),
                None => warnings.push(format!("index {name}: table {table} not found")),
            }
        }
        Statement::Comment { object_type, object_name, comment, .. } => {
            let text = comment.clone().unwrap_or_default();
            let parts: Vec<String> =
                object_name.0.iter().filter_map(|p| p.as_ident()).map(|i| i.value.clone()).collect();
            let (table, column) = match (object_type, parts.as_slice()) {
                (CommentObject::Table, [.., table]) => (table, None),
                (CommentObject::Column, [.., table, column]) => (table, Some(column)),
                _ => return false,
            };
            let id = find_table(project, table).map(|t| t.id.clone());
            let Some(element) = id.and_then(|id| project.element_mut(&id)) else {
                warnings.push(format!("comment on {table}: table not found"));
                return true;
            };
            match column {
                None => element.documentation = text,
                Some(column) => match find_column(element, column) {
                    Some(attribute) => attribute.comment = text,
                    None => warnings.push(format!("comment on {table}.{column}: column not found")),
                },
            }
        }
        _ => return false,
    }
    true
}

fn link_keys(project: &mut Project, keys: Vec<PendingKey>, warnings: &mut Vec<String>) -> Vec<Id> {
    let mut relationships = Vec::new();
    for key in keys {
        let label = if key.name.is_empty() { format!("{} -> {}", key.child, key.parent) } else { key.name.clone() };
        let (Some(child_id), Some(parent_id)) = (
            find_table(project, &key.child).map(|t| t.id.clone()),
            find_table(project, &key.parent).map(|t| t.id.clone()),
        ) else {
            warnings.push(format!("foreign key {label}: table not found, skipped"));
            continue;
        };
        let parent = &project.elements[&parent_id];
        let parent_ids: Vec<Option<Id>> = if key.parent_columns.is_empty() {
            parent.attributes.iter().filter(|a| a.primary).map(|a| Some(a.id.clone())).collect()
        } else {
            key.parent_columns
                .iter()
                .map(|n| parent.attributes.iter().find(|a| a.name.eq_ignore_ascii_case(n)).map(|a| a.id.clone()))
                .collect()
        };
        let child = &project.elements[&child_id];
        let child_ids: Vec<Option<Id>> = key
            .columns
            .iter()
            .map(|n| child.attributes.iter().find(|a| a.name.eq_ignore_ascii_case(n)).map(|a| a.id.clone()))
            .collect();
        if child_ids.is_empty()
            || child_ids.len() != parent_ids.len()
            || child_ids.iter().chain(&parent_ids).any(Option::is_none)
        {
            warnings.push(format!("foreign key {label}: columns do not match, skipped"));
            continue;
        }

        let pairs: Vec<(Id, Id)> = child_ids.into_iter().flatten().zip(parent_ids.into_iter().flatten()).collect();
        let Some(child) = project.element_mut(&child_id) else { continue };
        for (column_id, parent_column) in &pairs {
            if let Some(column) = child.attributes.iter_mut().find(|a| a.id == *column_id) {
                column.foreign = true;
                column.reference = Some(parent_column.clone());
            }
        }
        let columns: Vec<&Attribute> =
            child.attributes.iter().filter(|a| pairs.iter().any(|(id, _)| *id == a.id)).collect();
        let child_keys = child.attributes.iter().filter(|a| a.primary).count();
        let optional = columns.iter().any(|a| a.nullable);
        let one_to_one = (columns.len() == 1 && columns[0].unique)
            || (child_keys == columns.len() && columns.iter().all(|a| a.primary));

        let mut rel = Element::relation(Kind::Relationship, &parent_id, &child_id);
        rel.name = key.name;
        rel.identifying = columns.iter().all(|a| a.primary);
        rel.on_delete = key.on_delete;
        rel.on_update = key.on_update;
        rel.ends[0].multiplicity = if optional { "0..1" } else { "1" }.into();
        rel.ends[1].multiplicity = if one_to_one { "0..1" } else { "0..*" }.into();
        relationships.push(project.add(rel));
    }
    relationships
}

pub fn import(project: &mut Project, sql: &str, dialect: Option<Dialect>) -> Result<(Imported, Vec<Id>), String> {
    let statements = parse(sql, dialect)?;
    let mut warnings = Vec::new();
    let mut keys = Vec::new();
    let mut tables: Vec<Id> = Vec::new();
    let mut later = Vec::new();
    for statement in &statements {
        match statement {
            Statement::CreateTable(create) => tables.push(import_table(project, create, &mut keys, &mut warnings)),
            Statement::CreateView(create) => tables.push(import_view(project, create)),
            other => later.push(other),
        }
    }
    for statement in later {
        if !import_later(project, statement, &mut keys, &mut warnings) {
            warnings.push(format!("ignored: {}", summary(statement)));
        }
    }
    let relationships = link_keys(project, keys, &mut warnings);
    if tables.is_empty() {
        return Err("no CREATE TABLE statements found".into());
    }

    let counts = Imported { tables: tables.len(), relationships: relationships.len(), warnings };
    tables.extend(relationships);
    Ok((counts, tables))
}
