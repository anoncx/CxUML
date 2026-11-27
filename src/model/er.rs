use super::{new_id, Attribute, Element, Id, Kind, Project};

pub const SQL_TYPES: &[&str] = &[
    "INTEGER",
    "BIGINT",
    "SMALLINT",
    "SERIAL",
    "DECIMAL(10, 2)",
    "NUMERIC",
    "REAL",
    "DOUBLE PRECISION",
    "BOOLEAN",
    "CHAR(1)",
    "VARCHAR(255)",
    "TEXT",
    "DATE",
    "TIME",
    "TIMESTAMP",
    "TIMESTAMPTZ",
    "UUID",
    "JSON",
    "JSONB",
    "BYTEA",
    "BLOB",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cardinality {
    One,
    ZeroOne,
    OneMany,
    ZeroMany,
}

impl Cardinality {
    pub const ALL: [Cardinality; 4] = [Cardinality::One, Cardinality::ZeroOne, Cardinality::OneMany, Cardinality::ZeroMany];

    pub fn parse(text: &str) -> Cardinality {
        match text.replace(' ', "").to_ascii_lowercase().as_str() {
            "0..1" => Cardinality::ZeroOne,
            "*" | "0..*" | "0..n" | "n" | "many" | "m" => Cardinality::ZeroMany,
            "1..*" | "1..n" => Cardinality::OneMany,
            _ => Cardinality::One,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Cardinality::One => "1",
            Cardinality::ZeroOne => "0..1",
            Cardinality::OneMany => "1..*",
            Cardinality::ZeroMany => "0..*",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn is_many(self) -> bool {
        matches!(self, Cardinality::OneMany | Cardinality::ZeroMany)
    }

    pub fn is_optional(self) -> bool {
        matches!(self, Cardinality::ZeroOne | Cardinality::ZeroMany)
    }
}

pub fn snake(name: &str) -> String {
    let mut out = String::new();
    let mut prev_lower = false;
    for c in name.chars() {
        if !c.is_alphanumeric() {
            if !out.ends_with('_') {
                out.push('_');
            }
            prev_lower = false;
            continue;
        }
        if c.is_uppercase() && prev_lower {
            out.push('_');
        }
        out.extend(c.to_lowercase());
        prev_lower = c.is_lowercase() || c.is_numeric();
    }
    out.trim_matches('_').to_string()
}

pub fn primary_keys(e: &Element) -> Vec<&Attribute> {
    e.attributes.iter().filter(|a| a.primary).collect()
}

pub fn child_end(rel: &Element) -> usize {
    let many = |i: usize| Cardinality::parse(&rel.ends[i].multiplicity).is_many();
    if many(0) && !many(1) {
        0
    } else {
        1
    }
}

struct Link {
    parent: Id,
    child: Id,
    parent_optional: bool,
    child_many: bool,
}

fn tables(project: &Project, rel: &Element) -> Option<[Id; 2]> {
    let ends = [rel.source.clone()?, rel.target.clone()?];
    let is_table = |id: &Id| project.element(id).is_some_and(|e| e.kind.is_table());
    ends.iter().all(is_table).then_some(ends)
}

fn link_of(project: &Project, rel_id: &str) -> Option<Link> {
    let rel = project.element(rel_id).filter(|e| e.kind == Kind::Relationship)?;
    let ends = tables(project, rel)?;
    let card = |i: usize| Cardinality::parse(&rel.ends[i].multiplicity);
    if card(0).is_many() && card(1).is_many() {
        return None;
    }
    let child = child_end(rel);
    let parent = 1 - child;
    Some(Link {
        parent: ends[parent].clone(),
        child: ends[child].clone(),
        parent_optional: card(parent).is_optional(),
        child_many: card(child).is_many(),
    })
}

fn ensure_primary_key(project: &mut Project, table: &str) -> Vec<Attribute> {
    let Some(e) = project.element_mut(table) else { return Vec::new() };
    if primary_keys(e).is_empty() {
        let id = Attribute {
            id: new_id(),
            name: "id".into(),
            ty: "INTEGER".into(),
            primary: true,
            auto_increment: true,
            ..Default::default()
        };
        e.attributes.insert(0, id);
    }
    primary_keys(e).into_iter().cloned().collect()
}

pub fn referencing_type(ty: &str) -> String {
    match ty.to_ascii_uppercase().as_str() {
        "SMALLSERIAL" => "SMALLINT".into(),
        "SERIAL" => "INTEGER".into(),
        "BIGSERIAL" => "BIGINT".into(),
        _ => ty.to_string(),
    }
}

pub fn link_foreign_key(project: &mut Project, rel_id: &str) -> Vec<Id> {
    let Some(link) = link_of(project, rel_id) else { return Vec::new() };
    let keys = ensure_primary_key(project, &link.parent);
    let prefix = snake(&project.elements[&link.parent].name);
    let Some(child) = project.element_mut(&link.child) else { return Vec::new() };
    let mut at = child.attributes.iter().rposition(|a| a.primary).map_or(0, |i| i + 1);
    let mut added = Vec::new();
    for key in keys {
        let name = format!("{prefix}_{}", key.name);
        let existing = child
            .attributes
            .iter_mut()
            .find(|a| a.id != key.id && (a.reference.as_deref() == Some(key.id.as_str()) || a.name == name));
        if let Some(column) = existing {
            column.foreign = true;
            column.reference = Some(key.id);
            continue;
        }
        let column = Attribute {
            id: new_id(),
            name,
            ty: referencing_type(&key.ty),
            foreign: true,
            reference: Some(key.id),
            ..Default::default()
        };
        added.push(column.id.clone());
        child.attributes.insert(at, column);
        at += 1;
    }
    sync_foreign_key(project, rel_id);
    added
}

pub fn sync_foreign_key(project: &mut Project, rel_id: &str) {
    let Some(link) = link_of(project, rel_id) else { return };
    let identifying = project.element(rel_id).is_some_and(|r| r.identifying);
    let Some(parent) = project.element(&link.parent) else { return };
    let keys: Vec<Id> = primary_keys(parent).iter().map(|a| a.id.clone()).collect();
    let Some(child) = project.element_mut(&link.child) else { return };
    for column in child.attributes.iter_mut().filter(|a| a.reference.as_ref().is_some_and(|r| keys.contains(r))) {
        column.foreign = true;
        column.primary = identifying;
        column.nullable = link.parent_optional && !identifying;
        column.unique = !link.child_many && !column.primary;
    }
}

pub fn make_junction(project: &mut Project, rel_id: &str) -> Option<(Id, [Id; 2])> {
    let rel = project.element(rel_id).filter(|e| e.kind == Kind::Relationship)?;
    let ends = tables(project, rel)?;
    let many = |i: usize| Cardinality::parse(&rel.ends[i].multiplicity).is_many();
    if !(many(0) && many(1)) || ends[0] == ends[1] {
        return None;
    }
    let [first, second] = &ends;
    let (first_element, second_element) = (project.element(first)?, project.element(second)?);
    let mut junction = Element::new(Kind::Entity);
    junction.name = format!("{}_{}", snake(&first_element.name), snake(&second_element.name));
    junction.owner = first_element.owner.clone();
    let junction_id = project.add(junction);
    project.elements.remove(rel_id);
    let rels = ends.map(|parent| {
        let mut rel = Element::relation(Kind::Relationship, &parent, &junction_id);
        rel.ends[0].multiplicity = Cardinality::One.as_str().into();
        rel.ends[1].multiplicity = Cardinality::ZeroMany.as_str().into();
        rel.identifying = true;
        project.add(rel)
    });
    for id in &rels {
        link_foreign_key(project, id);
    }
    Some((junction_id, rels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::text::parse_column;

    fn table(project: &mut Project, name: &str, columns: &[&str]) -> Id {
        let mut e = Element::new(Kind::Entity);
        e.name = name.into();
        e.attributes = columns
            .iter()
            .map(|c| Attribute { id: new_id(), ..parse_column(c, &Attribute::default()) })
            .collect();
        project.add(e)
    }

    fn relate(project: &mut Project, parent: &str, parent_end: &str, child: &str, child_end: &str) -> Id {
        let mut rel = Element::relation(Kind::Relationship, parent, child);
        rel.ends[0].multiplicity = parent_end.into();
        rel.ends[1].multiplicity = child_end.into();
        project.add(rel)
    }

    fn column<'a>(project: &'a Project, table: &str, name: &str) -> &'a Attribute {
        project.element(table).unwrap().attributes.iter().find(|a| a.name == name).unwrap()
    }

    #[test]
    fn cardinality_parse_and_back() {
        assert_eq!(Cardinality::parse("0..1"), Cardinality::ZeroOne);
        assert_eq!(Cardinality::parse("0 .. *"), Cardinality::ZeroMany);
        assert_eq!(Cardinality::parse("N"), Cardinality::ZeroMany);
        assert_eq!(Cardinality::parse("many"), Cardinality::ZeroMany);
        assert_eq!(Cardinality::parse("1..n"), Cardinality::OneMany);
        assert_eq!(Cardinality::parse(""), Cardinality::One);
        for (i, c) in Cardinality::ALL.into_iter().enumerate() {
            assert_eq!(c.index(), i);
            assert_eq!(Cardinality::parse(c.as_str()), c);
        }
        assert!(Cardinality::OneMany.is_many() && !Cardinality::OneMany.is_optional());
        assert!(Cardinality::ZeroOne.is_optional() && !Cardinality::ZeroOne.is_many());
    }

    #[test]
    fn snake_case_names() {
        assert_eq!(snake("Order Item"), "order_item");
        assert_eq!(snake("OrderItem"), "order_item");
        assert_eq!(snake("  user-account "), "user_account");
        assert_eq!(snake("Table2Go"), "table2_go");
    }

    #[test]
    fn child_end_is_the_many_side() {
        let rel = |a: &str, b: &str| {
            let mut e = Element::relation(Kind::Relationship, "a", "b");
            e.ends[0].multiplicity = a.into();
            e.ends[1].multiplicity = b.into();
            e
        };
        assert_eq!(child_end(&rel("1", "0..*")), 1);
        assert_eq!(child_end(&rel("0..*", "1")), 0);
        assert_eq!(child_end(&rel("1", "1")), 1);
        assert_eq!(child_end(&rel("*", "*")), 1);
    }

    #[test]
    fn primary_keys_in_stored_order() {
        let mut p = Project::default();
        let t = table(&mut p, "T", &["a: INT PK", "b: INT", "c: INT PK"]);
        let names: Vec<&str> = primary_keys(p.element(&t).unwrap()).iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["a", "c"]);
    }

    #[test]
    fn one_to_many_adds_foreign_key_after_primary_keys() {
        let mut p = Project::default();
        let customer = table(&mut p, "Customer", &["id: SERIAL PK"]);
        let order = table(&mut p, "Order", &["id: INTEGER PK AI", "total: DECIMAL(10, 2)"]);
        let rel = relate(&mut p, &customer, "1", &order, "0..*");
        let added = link_foreign_key(&mut p, &rel);
        assert_eq!(added.len(), 1);
        let names: Vec<&str> = p.element(&order).unwrap().attributes.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["id", "customer_id", "total"]);
        let fk = column(&p, &order, "customer_id");
        assert_eq!(fk.id, added[0]);
        assert_eq!(fk.ty, "INTEGER");
        assert_eq!(fk.reference.as_ref(), Some(&column(&p, &customer, "id").id));
        assert!(fk.foreign && !fk.primary && !fk.nullable && !fk.unique && !fk.auto_increment);
    }

    #[test]
    fn optional_parent_makes_foreign_key_nullable() {
        let mut p = Project::default();
        let team = table(&mut p, "Team", &["id: INTEGER PK"]);
        let player = table(&mut p, "Player", &["id: INTEGER PK"]);
        let rel = relate(&mut p, &team, "0..1", &player, "0..*");
        link_foreign_key(&mut p, &rel);
        assert!(column(&p, &player, "team_id").nullable);
    }

    #[test]
    fn identifying_foreign_key_joins_primary_key() {
        let mut p = Project::default();
        let order = table(&mut p, "Order", &["id: INTEGER PK"]);
        let line = table(&mut p, "Order Line", &["no: INTEGER PK"]);
        let rel = relate(&mut p, &order, "1", &line, "1..*");
        p.element_mut(&rel).unwrap().identifying = true;
        link_foreign_key(&mut p, &rel);
        let fk = column(&p, &line, "order_id");
        assert!(fk.primary && fk.foreign && !fk.nullable && !fk.unique);
        let names: Vec<&str> = p.element(&line).unwrap().attributes.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["no", "order_id"]);
    }

    #[test]
    fn one_to_one_foreign_key_is_unique_on_the_target() {
        let mut p = Project::default();
        let user = table(&mut p, "User", &["id: INTEGER PK"]);
        let profile = table(&mut p, "Profile", &["id: INTEGER PK"]);
        let rel = relate(&mut p, &user, "1", &profile, "0..1");
        link_foreign_key(&mut p, &rel);
        assert!(column(&p, &profile, "user_id").unique);
    }

    #[test]
    fn existing_column_is_reused() {
        let mut p = Project::default();
        let customer = table(&mut p, "Customer", &["id: INTEGER PK"]);
        let order = table(&mut p, "Order", &["id: INTEGER PK", "customer_id: BIGINT", "buyer: INTEGER"]);
        let rel = relate(&mut p, &customer, "1", &order, "0..*");
        assert_eq!(link_foreign_key(&mut p, &rel).len(), 0);
        assert_eq!(p.element(&order).unwrap().attributes.len(), 3);
        let fk = column(&p, &order, "customer_id");
        assert!(fk.foreign);
        assert_eq!(fk.ty, "BIGINT");
        assert_eq!(fk.reference.as_ref(), Some(&column(&p, &customer, "id").id));

        let again = link_foreign_key(&mut p, &rel);
        assert!(again.is_empty());
        assert_eq!(p.element(&order).unwrap().attributes.len(), 3);

        let renamed = {
            let e = p.element_mut(&order).unwrap();
            e.attributes[1].name = "buyer_ref".into();
            e.attributes[1].id.clone()
        };
        link_foreign_key(&mut p, &rel);
        assert_eq!(p.element(&order).unwrap().attributes.len(), 3);
        assert!(p.element(&order).unwrap().attributes.iter().any(|a| a.id == renamed && a.foreign));
    }

    #[test]
    fn parent_without_primary_key_gets_id() {
        let mut p = Project::default();
        let customer = table(&mut p, "Customer", &["name: TEXT"]);
        let order = table(&mut p, "Order", &[]);
        let rel = relate(&mut p, &customer, "1", &order, "0..*");
        link_foreign_key(&mut p, &rel);
        let id = &p.element(&customer).unwrap().attributes[0];
        assert_eq!((id.name.as_str(), id.ty.as_str(), id.primary, id.auto_increment), ("id", "INTEGER", true, true));
        assert_eq!(column(&p, &order, "customer_id").ty, "INTEGER");
    }

    #[test]
    fn self_relationship_references_its_own_key() {
        let mut p = Project::default();
        let employee = table(&mut p, "Employee", &["id: INTEGER PK", "name: TEXT"]);
        let rel = relate(&mut p, &employee, "0..1", &employee, "0..*");
        assert_eq!(link_foreign_key(&mut p, &rel).len(), 1);
        let fk = column(&p, &employee, "employee_id");
        assert_eq!(fk.reference.as_ref(), Some(&column(&p, &employee, "id").id));
        assert!(fk.nullable);
    }

    #[test]
    fn many_to_many_adds_nothing() {
        let mut p = Project::default();
        let a = table(&mut p, "A", &["id: INTEGER PK"]);
        let b = table(&mut p, "B", &["id: INTEGER PK"]);
        let rel = relate(&mut p, &a, "0..*", &b, "0..*");
        assert!(link_foreign_key(&mut p, &rel).is_empty());
        assert_eq!(p.element(&b).unwrap().attributes.len(), 1);
    }

    #[test]
    fn sync_follows_identifying_and_cardinality_changes() {
        let mut p = Project::default();
        let parent = table(&mut p, "Parent", &["id: INTEGER PK"]);
        let child = table(&mut p, "Child", &["id: INTEGER PK"]);
        let rel = relate(&mut p, &parent, "0..1", &child, "0..*");
        link_foreign_key(&mut p, &rel);
        assert!(column(&p, &child, "parent_id").nullable);

        p.element_mut(&rel).unwrap().identifying = true;
        sync_foreign_key(&mut p, &rel);
        let fk = column(&p, &child, "parent_id");
        assert!(fk.primary && !fk.nullable);

        let r = p.element_mut(&rel).unwrap();
        r.identifying = false;
        r.ends[1].multiplicity = "0..1".into();
        sync_foreign_key(&mut p, &rel);
        let fk = column(&p, &child, "parent_id");
        assert!(!fk.primary && fk.nullable && fk.unique);
        assert_eq!(p.element(&child).unwrap().attributes.len(), 2);
    }

    #[test]
    fn junction_replaces_many_to_many() {
        let mut p = Project::default();
        let student = table(&mut p, "Student", &["id: INTEGER PK"]);
        let course = table(&mut p, "Course", &["code: VARCHAR(8) PK"]);
        let rel = relate(&mut p, &student, "0..*", &course, "0..*");
        let (junction, rels) = make_junction(&mut p, &rel).unwrap();
        assert!(p.element(&rel).is_none());
        let j = p.element(&junction).unwrap();
        assert_eq!(j.name, "student_course");
        let cols: Vec<(&str, &str, bool, bool, bool)> =
            j.attributes.iter().map(|a| (a.name.as_str(), a.ty.as_str(), a.primary, a.foreign, a.nullable)).collect();
        assert_eq!(cols, [("student_id", "INTEGER", true, true, false), ("course_code", "VARCHAR(8)", true, true, false)]);
        for (rel, parent) in rels.iter().zip([&student, &course]) {
            let r = p.element(rel).unwrap();
            assert!(r.identifying);
            assert_eq!((r.source.as_ref(), r.target.as_ref()), (Some(parent), Some(&junction)));
            assert_eq!((r.ends[0].multiplicity.as_str(), r.ends[1].multiplicity.as_str()), ("1", "0..*"));
        }
    }

    #[test]
    fn junction_needs_a_many_to_many() {
        let mut p = Project::default();
        let a = table(&mut p, "A", &["id: INTEGER PK"]);
        let b = table(&mut p, "B", &["id: INTEGER PK"]);
        let rel = relate(&mut p, &a, "1", &b, "0..*");
        assert!(make_junction(&mut p, &rel).is_none());
        assert!(p.element(&rel).is_some());
    }
}
