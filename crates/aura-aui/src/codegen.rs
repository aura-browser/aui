use crate::ast::*;
use crate::schema::{is_known_widget, is_leaf, primary_prop};
use crate::{AuiError, Compiled};
use std::collections::HashSet;

type CResult<T> = Result<T, AuiError>;

/// Lower a parsed document to a TypeLua chunk.
pub fn generate(doc: &Document) -> CResult<Compiled> {
    let mut em = Emitter::default();
    // Capture the host helpers and stdlib functions before any user script
    // can run or rebind globals.
    em.push(
        "local __aui_node, __aui_insert, __aui_tostring = __aui_node, table.insert, tostring",
        1,
    );

    if let Some(s) = &doc.script {
        // Emit the user's TypeLua verbatim, line for line, so type-checker
        // diagnostics and runtime line numbers refer to the original lines.
        for (i, line) in s.code.split('\n').enumerate() {
            em.lines.push(line.to_string());
            em.map.push(s.start_line.saturating_add(i as u32).max(1));
        }
    }

    if doc.view.tag != "Page" {
        return Err(AuiError {
            line: doc.view.line,
            column: doc.view.col,
            message: format!(
                "the document root must be Page(...), found '{}'",
                doc.view.tag
            ),
        });
    }

    em.push("function __aui_render()", doc.view.line);
    let props_var = emit_props(&mut em, &doc.view, true)?;
    let list_var = if doc.view.children.is_empty() {
        None
    } else {
        let cid = em.next();
        let name = format!("__aui_c_{cid}");
        em.push(&format!("local {name} = {{}}"), doc.view.line);
        emit_children(&mut em, &name, &doc.view.children, "Page")?;
        Some(name)
    };
    let children_expr = list_var.unwrap_or_else(|| "{}".into());
    em.push(
        &format!("return __aui_node(\"Page\", {props_var}, {children_expr})"),
        doc.view.line,
    );
    em.push("end", doc.view.line);

    Ok(Compiled {
        tlua_source: em.lines.join("\n") + "\n",
        line_map: em.map,
    })
}

#[derive(Default)]
struct Emitter {
    lines: Vec<String>,
    map: Vec<u32>,
    counter: u32,
}

impl Emitter {
    fn next(&mut self) -> u32 {
        self.counter += 1;
        self.counter
    }

    /// Push one logical line; embedded newlines (from multi-line Lua
    /// expressions) become separate generated lines mapped to the same AUI
    /// source line.
    fn push(&mut self, text: &str, aui_line: u32) {
        for part in text.split('\n') {
            self.lines.push(part.to_string());
            self.map.push(aui_line.max(1));
        }
    }
}

fn emit_props(em: &mut Emitter, w: &Widget, is_root: bool) -> CResult<String> {
    let props = resolve_props(w)?;
    let pid = em.next();
    let mut table = String::from("{");
    for (i, (name, value)) in props.iter().enumerate() {
        if i > 0 {
            table.push_str(", ");
        }
        table.push_str("[\"");
        table.push_str(name);
        table.push_str("\"] = ");
        table.push_str(&prop_value_expr(name, value));
    }
    table.push('}');
    let indent = if is_root { "" } else { "" };
    em.push(&format!("{indent}local __aui_p_{pid} = {table}"), w.line);
    Ok(format!("__aui_p_{pid}"))
}

fn resolve_props<'a>(w: &'a Widget) -> CResult<Vec<(String, &'a Value)>> {
    let mut out: Vec<(String, &'a Value)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for a in &w.args {
        let name = match &a.name {
            Some(n) => n.clone(),
            None => match primary_prop(&w.tag) {
                Some(Some(p)) => p.to_string(),
                Some(None) => {
                    return Err(AuiError {
                        line: w.line,
                        column: w.col,
                        message: format!(
                            "{} has no positional argument; write property: value",
                            w.tag
                        ),
                    })
                }
                None => unreachable!("widget validated before resolving props"),
            },
        };
        if !seen.insert(name.clone()) {
            return Err(AuiError {
                line: a.line,
                column: 1,
                message: format!("{}: duplicate property '{}'", w.tag, name),
            });
        }
        out.push((name, &a.value));
    }
    Ok(out)
}

fn validate_widget(w: &Widget, parent_tag: Option<&str>) -> CResult<()> {
    let err = |msg: String| AuiError {
        line: w.line,
        column: w.col,
        message: msg,
    };
    if !is_known_widget(&w.tag) {
        return Err(err(format!("unknown widget '{}'", w.tag)));
    }
    match &w.tag[..] {
        "Page" => {
            if parent_tag.is_some() {
                return Err(err("Page can only appear as the document root".into()));
            }
        }
        "Positioned" => {
            if parent_tag != Some("Stack") {
                return Err(err("Positioned can only be a direct child of Stack".into()));
            }
            if w.children.len() > 1 {
                return Err(err("Positioned accepts at most one child".into()));
            }
        }
        "Expanded" => {
            if !matches!(parent_tag, Some("Row") | Some("Column")) {
                return Err(err(
                    "Expanded can only be a direct child of Row or Column".into()
                ));
            }
            if w.children.len() != 1 {
                return Err(err("Expanded requires exactly one child".into()));
            }
        }
        "Spacer" => {
            if !matches!(parent_tag, Some("Row") | Some("Column")) {
                return Err(err(
                    "Spacer can only be a direct child of Row or Column".into()
                ));
            }
        }
        "SizedBox" | "Center" => {
            if w.children.len() > 1 {
                return Err(err(format!("{} accepts at most one child", w.tag)));
            }
        }
        _ => {}
    }
    if is_leaf(&w.tag) && !w.children.is_empty() {
        return Err(AuiError {
            line: w
                .children
                .first()
                .map(|e| element_line(e))
                .unwrap_or(w.line),
            column: 1,
            message: format!("{} does not accept children", w.tag),
        });
    }
    Ok(())
}

fn element_line(e: &Element) -> u32 {
    match e {
        Element::Widget(w) => w.line,
        Element::If { line, .. } => *line,
        Element::ForEach { line, .. } => *line,
    }
}

fn emit_widget(em: &mut Emitter, parent_list: &str, w: &Widget, parent_tag: &str) -> CResult<()> {
    validate_widget(w, Some(parent_tag))?;
    let props_var = emit_props(em, w, false)?;
    let children_expr = if w.children.is_empty() {
        "{}".to_string()
    } else {
        let cid = em.next();
        let name = format!("__aui_c_{cid}");
        em.push(&format!("local {name} = {{}}"), w.line);
        emit_children(em, &name, &w.children, &w.tag)?;
        name
    };
    em.push(
        &format!(
            "__aui_insert({parent_list}, __aui_node(\"{}\", {props_var}, {children_expr}))",
            escape_lua_string_content(&w.tag)
        ),
        w.line,
    );
    Ok(())
}

fn emit_children(
    em: &mut Emitter,
    parent_list: &str,
    children: &[Element],
    parent_tag: &str,
) -> CResult<()> {
    for el in children {
        match el {
            Element::Widget(w) => emit_widget(em, parent_list, w, parent_tag)?,
            Element::If {
                when,
                children,
                line,
            } => {
                em.push(&format!("if {} then", value_expr(when)), *line);
                emit_children(em, parent_list, children, parent_tag)?;
                em.push("end", *line);
            }
            Element::ForEach {
                items,
                as_name,
                children,
                line,
            } => {
                let n = em.next();
                em.push("do", *line);
                em.push(
                    &format!("local __aui_items_{n} = {}", value_expr(items)),
                    *line,
                );
                em.push(&format!("if __aui_items_{n} ~= nil then"), *line);
                em.push(&format!("for __aui_i_{n} = 1, #__aui_items_{n} do"), *line);
                em.push(
                    &format!("local {as_name} = __aui_items_{n}[__aui_i_{n}]"),
                    *line,
                );
                emit_children(em, parent_list, children, parent_tag)?;
                em.push("end", *line);
                em.push("end", *line);
                em.push("end", *line);
            }
        }
    }
    Ok(())
}

/// Event properties accept a bare function name (`onTap: save`) because
/// writing `onTap: @(save)` for every handler is noise. Everywhere else a
/// bare identifier is an enum-like string constant.
fn prop_value_expr(name: &str, v: &Value) -> String {
    if matches!(name, "onTap" | "onChange" | "onSubmit") {
        if let Value::Ident(id) = v {
            return format!("(({id}))");
        }
    }
    value_expr(v)
}

fn value_expr(v: &Value) -> String {
    match v {
        Value::Str(s) => lua_quote(s),
        Value::Template(parts) => {
            let mut segs: Vec<String> = Vec::with_capacity(parts.len());
            for p in parts {
                match p {
                    StrPart::Lit(s) => segs.push(lua_quote(s)),
                    StrPart::Expr { code, .. } => {
                        segs.push(format!("__aui_tostring(({code}))"));
                    }
                }
            }
            if segs.len() == 1 {
                segs.remove(0)
            } else {
                format!("({})", segs.join(" .. "))
            }
        }
        Value::Number(n) => number_expr(*n),
        Value::Color(c) | Value::Ident(c) => lua_quote(c),
        Value::Bool(b) => {
            if *b {
                "true".into()
            } else {
                "false".into()
            }
        }
        Value::Nil => "nil".into(),
        Value::List(items) => {
            let inner: Vec<String> = items.iter().map(value_expr).collect();
            format!("{{{}}}", inner.join(", "))
        }
        Value::Expr { code, .. } => format!("(({code}))"),
    }
}

fn number_expr(n: f64) -> String {
    if n == 0.0 {
        return "0".into();
    }
    let s = format!("{n}");
    if s.starts_with('-') {
        format!("({s})")
    } else {
        s
    }
}

fn lua_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    out.push_str(&escape_lua_string_content(s));
    out.push('"');
    out
}

fn escape_lua_string_content(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\{:03}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse;

    fn gen(src: &str) -> String {
        generate(&parse(src).unwrap()).unwrap().tlua_source
    }

    #[test]
    fn generates_render_function() {
        let out = gen(r#"Page(title: "Hi") { Text("Hello", size: 20) }"#);
        assert!(out.contains("function __aui_render()"));
        assert!(out.contains("__aui_node(\"Page\""));
        assert!(out.contains("__aui_node(\"Text\""));
        assert!(out.contains("[\"size\"] = 20"));
    }

    #[test]
    fn positional_args_map_to_primary_props() {
        let out = gen(r#"Page { Button("Save", onTap: @(save)) }"#);
        assert!(out.contains("[\"label\"] = \"Save\""));
        assert!(out.contains("[\"onTap\"] = ((save))"));
    }

    #[test]
    fn rejects_duplicate_and_bad_positional() {
        let doc = parse(r#"Page { Text("a", text: "b") }"#).unwrap();
        let e = generate(&doc).unwrap_err();
        assert!(e.message.contains("duplicate"));
        let doc = parse(r#"Page { Column("a") }"#).unwrap();
        let e = generate(&doc).unwrap_err();
        assert!(e.message.contains("positional"));
    }

    #[test]
    fn foreach_and_if_generate_control_flow() {
        let out = gen(
            r#"Page { If(when: @(n > 0)) { ForEach(items: @(xs), as: "x") { Text("${x}") } } }"#,
        );
        assert!(out.contains("if ((n > 0)) then"));
        assert!(out.contains("local x = __aui_items_"));
        assert!(out.contains("__aui_tostring((x))"));
    }

    #[test]
    fn rejects_misplaced_widgets() {
        let e =
            generate(&parse("Page { Positioned(left: 1) { Text(\"x\") } }").unwrap()).unwrap_err();
        assert!(e.message.contains("Stack"));
        let e = generate(&parse("Page { Expanded { Text(\"x\") } }").unwrap()).unwrap_err();
        assert!(e.message.contains("Row or Column"));
        let e = generate(&parse("Page { Text(\"x\") { Text(\"y\") } }").unwrap()).unwrap_err();
        assert!(e.message.contains("does not accept children"));
    }

    #[test]
    fn callback_identifiers_reference_functions() {
        let out = gen(r#"Page { Button("Go", onTap: save) }"#);
        assert!(out.contains("[\"onTap\"] = ((save))"));
        let out = gen(r#"Page { Text("x", color: accent) }"#);
        assert!(out.contains("[\"color\"] = \"accent\""));
    }

    #[test]
    fn escapes_strings_safely() {
        let out = gen("Page { Text(\"line\\nquote\\\"backslash\\\\ \\u{1F331}\") }");
        assert!(out.contains("line\\nquote\\\"backslash\\\\ 🌱"));
    }
}
