//! AUI — the Aura User Interface description language.
//!
//! AUI is a Flutter-style, declarative widget language for the Aura web.
//! It is deliberately **not** HTML and has **no** CSS: every layout and
//! style decision is an explicit widget property, and every dynamic value
//! is a TypeLua expression. This crate parses `.aui` documents and lowers
//! them to a single TypeLua chunk that builds a widget tree through
//! `__aui_node(tag, props, children)`.
//!
//! ```text
//! Page(title: "Counter") {
//!   Column(padding: 32, gap: 12) {
//!     Text("Count: ${count}", size: 32, weight: 700)
//!     Button("Add one", icon: "plus", onTap: @(function() count = count + 1 end))
//!   }
//! }
//!
//! script {
//!   local count: integer = 0
//! }
//! ```
//!
//! SPDX-License-Identifier: MIT

pub mod ast;
pub mod codegen;
pub mod parser;
pub mod schema;
pub mod theme;
pub mod widget;

pub use ast::{Document, Element, Script, StrPart, Value, Widget};
pub use schema::{is_known_widget, is_leaf, primary_prop, WIDGETS};
pub use theme::{RegionStyle, ThemeTokens, UiStyle};
pub use widget::{
    CallbackArg, CallbackRef, Color, Length, PropValue, WidgetNode, MAX_CHILDREN_PER_NODE,
    MAX_DEPTH, MAX_NODES, MAX_TEXT_BYTES,
};

use std::fmt;

/// A compile-time AUI diagnostic, already in source (`.aui`) coordinates.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AuiError {
    pub line: u32,
    pub column: u32,
    pub message: String,
}

impl fmt::Display for AuiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for AuiError {}

/// Output of lowering a document: one TypeLua chunk plus a line map back to
/// the original `.aui` source (`line_map[generated_line - 1] == aui_line`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compiled {
    pub tlua_source: String,
    pub line_map: Vec<u32>,
}

/// Map a 1-based line number in the generated TypeLua chunk back to the
/// originating `.aui` line (falls back to 1 when out of range).
pub fn map_line(compiled: &Compiled, tlua_line: u32) -> u32 {
    if tlua_line == 0 {
        return 1;
    }
    compiled
        .line_map
        .get(tlua_line as usize - 1)
        .copied()
        .unwrap_or(1)
}

/// Parse and lower an `.aui` document.
pub fn compile(source: &str) -> Result<Compiled, Vec<AuiError>> {
    let doc = parser::parse(source).map_err(|e| vec![e])?;
    codegen::generate(&doc).map_err(|e| vec![e])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_basic_page() {
        let src = r#"
Page(title: "Counter") {
  Column(padding: 32, gap: 12) {
    Text("Count: ${count}", size: 32, weight: 700)
    Button("Add", icon: "plus", onTap: @(function() count = count + 1 end))
  }
}

script {
  local count: integer = 0
}
"#;
        let out = compile(src).expect("should compile");
        assert!(out.tlua_source.contains("function __aui_render()"));
        assert!(out.tlua_source.contains("tostring((count))"));
        assert!(out.tlua_source.contains("\"Count: \""));
        assert!(out.tlua_source.contains("local count: integer = 0"));
        assert_eq!(out.line_map.len(), out.tlua_source.lines().count());
    }

    #[test]
    fn rejects_unknown_widget() {
        let err = compile("Page { TotallyMadeUp() }").unwrap_err();
        assert!(err[0].message.contains("unknown widget"));
    }

    #[test]
    fn rejects_non_page_root() {
        let err = compile("Column { Text(\"x\") }").unwrap_err();
        assert!(err[0].message.contains("Page"));
    }

    #[test]
    fn map_lines_point_at_view_and_script() {
        let src = "Page(title: \"T\") {\n  Text(\"hi\")\n}\n\nscript {\n  local x: number = 1\n}\n";
        let c = compile(src).unwrap();
        let text_line = c
            .tlua_source
            .lines()
            .position(|l| l.contains("\"hi\""))
            .unwrap() as u32
            + 1;
        assert_eq!(map_line(&c, text_line), 2);
        let script_line = c
            .tlua_source
            .lines()
            .position(|l| l.contains("local x: number = 1"))
            .unwrap() as u32
            + 1;
        assert_eq!(map_line(&c, script_line), 6);
    }
}
