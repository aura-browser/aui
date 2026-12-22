//! AST for AUI documents.

#[derive(Clone, Debug)]
pub struct Document {
    pub view: Widget,
    pub script: Option<Script>,
}

/// Raw TypeLua block. `code` is byte-for-byte the text between the braces so
/// line numbers can be preserved exactly.
#[derive(Clone, Debug)]
pub struct Script {
    pub code: String,
    /// 1-based line on which `code` starts (the position right after `{`).
    pub start_line: u32,
}

#[derive(Clone, Debug)]
pub struct Widget {
    pub tag: String,
    pub args: Vec<Arg>,
    pub children: Vec<Element>,
    pub line: u32,
    pub col: u32,
}

#[derive(Clone, Debug)]
pub struct Arg {
    pub name: Option<String>,
    pub value: Value,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub enum Element {
    Widget(Widget),
    If {
        when: Value,
        children: Vec<Element>,
        line: u32,
    },
    ForEach {
        items: Value,
        as_name: String,
        children: Vec<Element>,
        line: u32,
    },
}

#[derive(Clone, Debug)]
pub enum Value {
    Str(String),
    Template(Vec<StrPart>),
    Number(f64),
    /// Normalized `#RRGGBB` or `#RRGGBBAA`.
    Color(String),
    Ident(String),
    Bool(bool),
    Nil,
    List(Vec<Value>),
    /// Raw TypeLua expression from `@(...)`.
    Expr {
        code: String,
        line: u32,
    },
}

#[derive(Clone, Debug)]
pub enum StrPart {
    Lit(String),
    Expr { code: String, line: u32 },
}
