use super::{Attribute, Operation, Param, Visibility};

fn visibility_prefix(v: Visibility, show: bool) -> String {
    if show {
        v.symbol().to_string()
    } else {
        String::new()
    }
}

fn split_visibility(s: &str) -> (Option<Visibility>, &str) {
    let s = s.trim();
    match s.chars().next().and_then(Visibility::from_symbol) {
        Some(v) => (Some(v), s[1..].trim_start()),
        None => (None, s),
    }
}

fn split_last(s: &str, open: char, close: char) -> (&str, Option<&str>) {
    let t = s.trim_end();
    if t.ends_with(close) {
        if let Some(i) = t.rfind(open) {
            return (t[..i].trim_end(), Some(&t[i + 1..t.len() - 1]));
        }
    }
    (t, None)
}

fn split_once_trim(s: &str, c: char) -> (&str, Option<&str>) {
    match s.split_once(c) {
        Some((a, b)) => (a.trim(), Some(b.trim())),
        None => (s.trim(), None),
    }
}

pub fn format_attribute(a: &Attribute, show_visibility: bool) -> String {
    let mut s = visibility_prefix(a.visibility, show_visibility);
    s.push_str(&a.name);
    if !a.ty.is_empty() {
        s.push_str(": ");
        s.push_str(&a.ty);
    }
    if !a.multiplicity.is_empty() {
        s.push_str(&format!("[{}]", a.multiplicity));
    }
    if !a.default.is_empty() {
        s.push_str(" = ");
        s.push_str(&a.default);
    }
    if a.read_only {
        s.push_str(" {readOnly}");
    }
    s
}

pub fn format_slot(a: &Attribute) -> String {
    if a.default.is_empty() {
        a.name.clone()
    } else {
        format!("{} = {}", a.name, a.default)
    }
}

pub fn format_column(a: &Attribute) -> String {
    let mut s = a.name.clone();
    if !a.ty.is_empty() {
        s.push_str(": ");
        s.push_str(&a.ty);
    }
    s
}

pub fn format_column_full(a: &Attribute) -> String {
    let mut s = format_column(a);
    for (on, word) in [(a.primary, "PK"), (a.foreign, "FK"), (a.unique, "UNIQUE"), (a.nullable && !a.primary, "NULL"), (a.auto_increment, "AI")] {
        if on {
            s.push(' ');
            s.push_str(word);
        }
    }
    if !a.default.is_empty() {
        s.push_str(" DEFAULT ");
        s.push_str(&a.default);
    }
    s
}

pub fn column_key(a: &Attribute) -> &'static str {
    match (a.primary, a.foreign) {
        (true, true) => "PF",
        (true, false) => "PK",
        (false, true) => "FK",
        _ if a.unique => "UK",
        _ => "",
    }
}

fn column_tokens(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut quote, mut from) = (0i32, None, None);
    for (i, c) in s.char_indices() {
        if c.is_whitespace() && depth == 0 && quote.is_none() {
            if let Some(f) = from.take() {
                out.push(&s[f..i]);
            }
            continue;
        }
        from.get_or_insert(i);
        match (c, quote) {
            ('\'' | '"', None) => quote = Some(c),
            (_, Some(q)) if c == q => quote = None,
            ('(', None) => depth += 1,
            (')', None) => depth -= 1,
            _ => {}
        }
    }
    if let Some(f) = from {
        out.push(&s[f..]);
    }
    out
}

pub fn parse_column(text: &str, base: &Attribute) -> Attribute {
    let text = text.trim();
    let head = text.find(['(', '\'', '"']).map_or(text, |i| &text[..i]);
    let (name, rest) = match head.find(':') {
        Some(i) => (text[..i].trim(), &text[i + 1..]),
        None => text.split_once(char::is_whitespace).map_or((text, ""), |(n, r)| (n, r)),
    };
    let mut a = Attribute { name: name.to_string(), ..base.clone() };
    let mut ty: Vec<&str> = Vec::new();
    let mut in_type = true;
    let mut tokens = column_tokens(rest).into_iter().peekable();
    while let Some(token) = tokens.next() {
        let keyword = token.to_ascii_uppercase();
        match keyword.as_str() {
            "PK" => a.primary = true,
            "PRIMARY" if tokens.next_if(|t| t.eq_ignore_ascii_case("key")).is_some() => a.primary = true,
            "FK" => a.foreign = true,
            "UNIQUE" | "UK" | "UQ" => a.unique = true,
            "NULL" => a.nullable = true,
            "NOT" if tokens.next_if(|t| t.eq_ignore_ascii_case("null")).is_some() => a.nullable = false,
            "NN" => a.nullable = false,
            "AI" | "AUTO_INCREMENT" | "AUTOINCREMENT" | "IDENTITY" => a.auto_increment = true,
            "DEFAULT" => a.default = tokens.next().unwrap_or_default().to_string(),
            _ if in_type => {
                ty.push(token);
                continue;
            }
            _ => continue,
        }
        in_type = false;
    }
    if !ty.is_empty() {
        a.ty = ty.join(" ");
    }
    if a.primary {
        a.nullable = false;
    }
    a
}

pub fn parse_attribute(text: &str, base: &Attribute) -> Attribute {
    let (vis, rest) = split_visibility(text);
    let (rest, props) = split_last(rest, '{', '}');
    let (rest, default) = split_once_trim(rest, '=');
    let (name, ty) = split_once_trim(rest, ':');
    let (ty, mult) = ty.map(|t| split_last(t, '[', ']')).unwrap_or(("", None));
    Attribute {
        name: name.to_string(),
        ty: ty.trim().to_string(),
        visibility: vis.unwrap_or(base.visibility),
        multiplicity: mult.unwrap_or("").trim().to_string(),
        default: default.unwrap_or("").to_string(),
        read_only: props.is_some_and(|p| p.split(',').any(|x| x.trim() == "readOnly")),
        ..base.clone()
    }
}

pub fn format_operation(o: &Operation, show_visibility: bool, show_signature: bool) -> String {
    let mut s = visibility_prefix(o.visibility, show_visibility);
    s.push_str(&o.name);
    s.push('(');
    if show_signature {
        let params: Vec<String> = o
            .params
            .iter()
            .map(|p| {
                let mut t = p.name.clone();
                if !p.ty.is_empty() {
                    t.push_str(": ");
                    t.push_str(&p.ty);
                }
                if !p.default.is_empty() {
                    t.push_str(" = ");
                    t.push_str(&p.default);
                }
                t
            })
            .collect();
        s.push_str(&params.join(", "));
    }
    s.push(')');
    if show_signature && !o.ret.is_empty() {
        s.push_str(": ");
        s.push_str(&o.ret);
    }
    s
}

fn nesting(s: &str) -> impl Iterator<Item = (usize, char, i32)> + '_ {
    s.char_indices().scan(0, |depth, (i, c)| {
        let level = *depth;
        match c {
            '<' | '(' | '[' => *depth += 1,
            '>' | ')' | ']' => *depth -= 1,
            _ => {}
        }
        Some((i, c, level))
    })
}

fn split_params(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut from = 0;
    for (i, c, level) in nesting(s) {
        if c == ',' && level == 0 {
            out.push(&s[from..i]);
            from = i + 1;
        }
    }
    out.push(&s[from..]);
    out
}

pub fn parse_operation(text: &str, base: &Operation) -> Operation {
    let (vis, rest) = split_visibility(text);
    let open = rest.find('(');
    let close = open.and_then(|a| nesting(&rest[a..]).find(|&(_, c, level)| c == ')' && level == 1).map(|(i, _, _)| a + i));
    let (head, tail) = match (open, close) {
        (Some(a), Some(b)) => (&rest[..a], Some((&rest[a + 1..b], &rest[b + 1..]))),
        _ => (rest, None),
    };
    let (params, ret) = match tail {
        Some((inner, after)) => {
            let params = split_params(inner)
                .into_iter()
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(|p| {
                    let (p, default) = split_once_trim(p, '=');
                    let (name, ty) = split_once_trim(p, ':');
                    Param { name: name.into(), ty: ty.unwrap_or("").into(), default: default.unwrap_or("").into() }
                })
                .collect();
            let ret = after.trim().strip_prefix(':').map(|r| r.trim().to_string()).unwrap_or_default();
            (params, ret)
        }
        None => (base.params.clone(), base.ret.clone()),
    };
    Operation { name: head.trim().to_string(), visibility: vis.unwrap_or(base.visibility), params, ret, ..base.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attribute_roundtrip() {
        let a = parse_attribute("-AccentColor: Color[0..1] = Red {readOnly}", &Attribute::default());
        assert_eq!(a.visibility, Visibility::Private);
        assert_eq!(a.name, "AccentColor");
        assert_eq!(a.ty, "Color");
        assert_eq!(a.multiplicity, "0..1");
        assert_eq!(a.default, "Red");
        assert!(a.read_only);
        assert_eq!(format_attribute(&a, true), "-AccentColor: Color[0..1] = Red {readOnly}");
    }

    #[test]
    fn operation_roundtrip() {
        let o = parse_operation("#CsGeoForm(x: int, y: int = 0): void", &Operation::default());
        assert_eq!(o.visibility, Visibility::Protected);
        assert_eq!(o.params.len(), 2);
        assert_eq!(o.params[1].default, "0");
        assert_eq!(o.ret, "void");
        assert_eq!(format_operation(&o, true, true), "#CsGeoForm(x: int, y: int = 0): void");
        assert_eq!(format_operation(&o, false, false), "CsGeoForm()");
    }

    #[test]
    fn generic_signatures_keep_their_commas() {
        let o = parse_operation("+route(map: HashMap<Id, Rect>, at: (f64, f64)): Option<(usize, usize)>", &Operation::default());
        assert_eq!(o.params.len(), 2);
        assert_eq!(o.params[0].ty, "HashMap<Id, Rect>");
        assert_eq!(o.params[1].ty, "(f64, f64)");
        assert_eq!(o.ret, "Option<(usize, usize)>");
    }

    #[test]
    fn plain_name_keeps_base() {
        let base = Operation { visibility: Visibility::Private, ..Default::default() };
        let o = parse_operation("run", &base);
        assert_eq!(o.name, "run");
        assert_eq!(o.visibility, Visibility::Private);
    }

    #[test]
    fn column_roundtrip() {
        let a = Attribute {
            name: "email".into(),
            ty: "VARCHAR(255)".into(),
            unique: true,
            nullable: true,
            default: "''".into(),
            ..Default::default()
        };
        let text = format_column_full(&a);
        assert_eq!(text, "email: VARCHAR(255) UNIQUE NULL DEFAULT ''");
        assert_eq!(parse_column(&text, &Attribute::default()), a);
        let id = Attribute { name: "id".into(), ty: "INTEGER".into(), primary: true, auto_increment: true, ..Default::default() };
        assert_eq!(format_column_full(&id), "id: INTEGER PK AI");
        assert_eq!(parse_column("id: INTEGER PK AI", &Attribute::default()), id);
    }

    #[test]
    fn column_multi_word_types_and_sql_style() {
        let a = parse_column("price DECIMAL(10, 2) not null", &Attribute { nullable: true, ..Default::default() });
        assert_eq!((a.name.as_str(), a.ty.as_str(), a.nullable), ("price", "DECIMAL(10, 2)", false));
        assert_eq!(parse_column("x: DOUBLE PRECISION", &Attribute::default()).ty, "DOUBLE PRECISION");
        assert_eq!(parse_column("t: TIMESTAMP WITH TIME ZONE null", &Attribute::default()).ty, "TIMESTAMP WITH TIME ZONE");
        assert_eq!(parse_column("n: CHARACTER VARYING(20) uk", &Attribute::default()).ty, "CHARACTER VARYING(20)");
    }

    #[test]
    fn column_keywords_any_case() {
        let a = parse_column("id: int primary key auto_increment", &Attribute::default());
        assert!(a.primary && a.auto_increment && !a.nullable);
        let a = parse_column("owner_id: int fk uq nn", &Attribute { nullable: true, ..Default::default() });
        assert!(a.foreign && a.unique && !a.nullable);
    }

    #[test]
    fn column_without_flags_keeps_base() {
        let base = Attribute { primary: true, foreign: true, unique: true, auto_increment: true, comment: "c".into(), ..Default::default() };
        let a = parse_column("renamed: BIGINT", &base);
        assert_eq!(a, Attribute { name: "renamed".into(), ty: "BIGINT".into(), ..base });
    }

    #[test]
    fn column_default_keeps_quoted_value_and_colon() {
        let a = parse_column("at: TIME DEFAULT '12:30 pm' NULL", &Attribute::default());
        assert_eq!((a.ty.as_str(), a.default.as_str(), a.nullable), ("TIME", "'12:30 pm'", true));
    }

    #[test]
    fn column_key_marks_unique() {
        assert_eq!(column_key(&Attribute { unique: true, ..Default::default() }), "UK");
        assert_eq!(column_key(&Attribute { unique: true, foreign: true, ..Default::default() }), "FK");
    }
}
