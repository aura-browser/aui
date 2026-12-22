use crate::ast::*;
use crate::AuiError;

type PResult<T> = Result<T, AuiError>;

#[derive(Clone, Copy)]
struct Mark {
    pos: usize,
    line: u32,
    col: u32,
}

/// Parse an `.aui` document.
pub fn parse(source: &str) -> PResult<Document> {
    Parser::new(source).parse_document()
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
    line: u32,
    col: u32,
}

const LUA_KEYWORDS: &[&str] = &[
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in",
    "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
];

fn is_lua_keyword(s: &str) -> bool {
    LUA_KEYWORDS.contains(&s)
}

fn valid_loop_var(name: &str) -> Result<(), String> {
    let mut it = name.chars();
    let Some(first) = it.next() else {
        return Err("ForEach: loop variable name cannot be empty".into());
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return Err(format!("ForEach: '{name}' is not a valid Lua identifier"));
    }
    if !it.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("ForEach: '{name}' is not a valid Lua identifier"));
    }
    if is_lua_keyword(name) {
        return Err(format!("ForEach: '{name}' is a Lua keyword"));
    }
    if name.starts_with("__aui") {
        return Err("ForEach: loop variable names starting with '__aui' are reserved".into());
    }
    Ok(())
}

impl Parser {
    fn new(source: &str) -> Self {
        let mut chars: Vec<char> = source.chars().collect();
        // A leading BOM is metadata, not content; drop it so line 1 works.
        let had_bom = chars.first() == Some(&'\u{feff}');
        if had_bom {
            chars.remove(0);
        }
        Parser {
            chars,
            pos: 0,
            line: 1,
            col: 1,
        }
    }

    fn mark(&self) -> Mark {
        Mark {
            pos: self.pos,
            line: self.line,
            col: self.col,
        }
    }

    fn restore(&mut self, m: Mark) {
        self.pos = m.pos;
        self.line = m.line;
        self.col = m.col;
    }

    fn loc(&self) -> (u32, u32) {
        (self.line, self.col)
    }

    fn err(&self, message: impl Into<String>) -> AuiError {
        AuiError {
            line: self.line,
            column: self.col,
            message: message.into(),
        }
    }

    fn err_at(&self, line: u32, col: u32, message: impl Into<String>) -> AuiError {
        AuiError {
            line,
            column: col,
            message: message.into(),
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_n(&self, n: usize) -> Option<char> {
        self.chars.get(self.pos + n).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.chars.get(self.pos).copied()?;
        self.pos += 1;
        if c == '\n' {
            self.line = self.line.saturating_add(1);
            self.col = 1;
        } else {
            self.col = self.col.saturating_add(1);
        }
        Some(c)
    }

    fn starts_with(&self, s: &str) -> bool {
        s.chars()
            .enumerate()
            .all(|(i, c)| self.chars.get(self.pos + i) == Some(&c))
    }

    /// Skip whitespace plus `//` line comments and `/* ... */` block comments.
    fn skip_ws_comments(&mut self) -> PResult<()> {
        loop {
            while matches!(self.peek(), Some(c) if c.is_whitespace()) {
                self.bump();
            }
            if self.starts_with("//") {
                while let Some(c) = self.peek() {
                    if c == '\n' {
                        break;
                    }
                    self.bump();
                }
                continue;
            }
            if self.starts_with("/*") {
                let (line, col) = self.loc();
                self.bump();
                self.bump();
                let mut closed = false;
                while self.peek().is_some() {
                    if self.starts_with("*/") {
                        self.bump();
                        self.bump();
                        closed = true;
                        break;
                    }
                    self.bump();
                }
                if !closed {
                    return Err(self.err_at(line, col, "unterminated block comment"));
                }
                continue;
            }
            break;
        }
        Ok(())
    }

    fn parse_ident(&mut self) -> PResult<String> {
        let mut s = String::new();
        match self.peek() {
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                s.push(c);
                self.bump();
            }
            _ => return Err(self.err("expected a name")),
        }
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '_' {
                s.push(c);
                self.bump();
            } else {
                break;
            }
        }
        Ok(s)
    }

    /// Consume an identifier if one starts here; returns `None` without
    /// moving the cursor otherwise.
    fn try_take_ident(&mut self) -> Option<String> {
        let m = self.mark();
        match self.parse_ident() {
            Ok(s) => Some(s),
            Err(_) => {
                self.restore(m);
                None
            }
        }
    }

    fn parse_document(&mut self) -> PResult<Document> {
        let mut view: Option<Widget> = None;
        let mut script: Option<Script> = None;
        loop {
            self.skip_ws_comments()?;
            if self.peek().is_none() {
                break;
            }
            let m = self.mark();
            if let Some(id) = self.try_take_ident() {
                if id == "script" {
                    self.skip_ws_comments()?;
                    if self.peek() == Some('{') {
                        if script.is_some() {
                            return Err(self.err("only one script { ... } block is allowed"));
                        }
                        let (open_line, open_col) = self.loc();
                        self.bump(); // '{'
                        let start_line = self.line;
                        let code =
                            self.scan_lua_balanced('{', '}', open_line, open_col, "script block")?;
                        script = Some(Script { code, start_line });
                        continue;
                    }
                    return Err(self.err("expected '{' after 'script'"));
                }
                self.restore(m);
            }
            if view.is_some() {
                return Err(self.err("unexpected content after the root Page widget"));
            }
            let w = self.parse_widget()?;
            view = Some(w);
        }
        let view = view.ok_or_else(|| {
            self.err_at(1, 1, "missing view: expected a Page(...) { ... } widget")
        })?;
        Ok(Document { view, script })
    }

    fn parse_widget(&mut self) -> PResult<Widget> {
        let (line, col) = self.loc();
        let tag = self.parse_ident()?;
        self.skip_ws_comments()?;
        let args = if self.peek() == Some('(') {
            self.parse_arg_list()?
        } else {
            Vec::new()
        };
        self.skip_ws_comments()?;
        let children = if self.peek() == Some('{') {
            self.parse_children()?
        } else {
            Vec::new()
        };
        Ok(Widget {
            tag,
            args,
            children,
            line,
            col,
        })
    }

    fn parse_arg_list(&mut self) -> PResult<Vec<Arg>> {
        let (open_line, open_col) = self.loc();
        self.bump(); // '('
        let mut args = Vec::new();
        loop {
            self.skip_ws_comments()?;
            match self.peek() {
                None => {
                    return Err(self.err_at(
                        open_line,
                        open_col,
                        "unclosed argument list: missing ')'",
                    ))
                }
                Some(')') => {
                    self.bump();
                    break;
                }
                Some('}') => {
                    return Err(self.err_at(
                        open_line,
                        open_col,
                        "unclosed argument list: missing ')' before '}'",
                    ))
                }
                _ => {}
            }
            let line = self.line;
            let col = self.col;
            let m = self.mark();
            let mut name = None;
            if let Some(id) = self.try_take_ident() {
                self.skip_ws_comments()?;
                if self.peek() == Some(':') {
                    self.bump();
                    self.skip_ws_comments()?;
                    name = Some(id);
                } else {
                    self.restore(m);
                }
            }
            let value = self.parse_value().map_err(|mut e| {
                if e.line == self.line
                    && e.column == self.col
                    && e.message.starts_with("expected a value")
                {
                    if let Some(n) = &name {
                        e.message = format!("expected a value for property '{n}'");
                        e.line = line;
                        e.column = col;
                    }
                }
                e
            })?;
            args.push(Arg { name, value, line });
            self.skip_ws_comments()?;
            match self.peek() {
                Some(',') => {
                    self.bump();
                }
                Some(')') => {
                    self.bump();
                    break;
                }
                None => {
                    return Err(self.err_at(
                        open_line,
                        open_col,
                        "unclosed argument list: missing ')'",
                    ))
                }
                // Whitespace/newline separated arguments are allowed; the next
                // loop iteration parses the following argument.
                _ => {}
            }
        }
        Ok(args)
    }

    fn parse_children(&mut self) -> PResult<Vec<Element>> {
        let (open_line, open_col) = self.loc();
        self.bump(); // '{'
        let mut elems = Vec::new();
        loop {
            self.skip_ws_comments()?;
            match self.peek() {
                None => {
                    return Err(self.err_at(
                        open_line,
                        open_col,
                        "unclosed children block: missing '}'",
                    ))
                }
                Some('}') => {
                    self.bump();
                    break;
                }
                Some(',') | Some(';') => {
                    self.bump();
                    continue;
                }
                _ => {}
            }
            let (line, col) = self.loc();
            let m = self.mark();
            if let Some(id) = self.try_take_ident() {
                if id == "If" || id == "ForEach" {
                    self.skip_ws_comments()?;
                    if self.peek() == Some('(') {
                        let args = self.parse_arg_list()?;
                        self.skip_ws_comments()?;
                        if self.peek() != Some('{') {
                            return Err(self.err_at(
                                line,
                                col,
                                format!("{id} requires a {{ ... }} block"),
                            ));
                        }
                        let children = self.parse_children()?;
                        if id == "If" {
                            let mut when: Option<Value> = None;
                            for a in args {
                                match a.name.as_deref() {
                                    Some("when") => {
                                        if when.is_some() {
                                            return Err(self.err_at(
                                                a.line,
                                                1,
                                                "If: duplicate 'when' argument",
                                            ));
                                        }
                                        when = Some(a.value);
                                    }
                                    _ => {
                                        return Err(self.err_at(
                                            a.line,
                                            1,
                                            "If only accepts the 'when' argument",
                                        ))
                                    }
                                }
                            }
                            let when = when.ok_or_else(|| {
                                self.err_at(line, col, "If requires when: @(condition)")
                            })?;
                            elems.push(Element::If {
                                when,
                                children,
                                line,
                            });
                        } else {
                            let mut items: Option<Value> = None;
                            let mut as_name: Option<String> = None;
                            for a in args {
                                match a.name.as_deref() {
                                    Some("items") => {
                                        if items.is_some() {
                                            return Err(self.err_at(
                                                a.line,
                                                1,
                                                "ForEach: duplicate 'items' argument",
                                            ));
                                        }
                                        items = Some(a.value);
                                    }
                                    Some("as") => {
                                        if as_name.is_some() {
                                            return Err(self.err_at(
                                                a.line,
                                                1,
                                                "ForEach: duplicate 'as' argument",
                                            ));
                                        }
                                        match a.value {
                                            Value::Str(s) => {
                                                valid_loop_var(&s).map_err(|msg| {
                                                    self.err_at(a.line, 1, msg)
                                                })?;
                                                as_name = Some(s);
                                            }
                                            _ => {
                                                return Err(self.err_at(
                                                    a.line,
                                                    1,
                                                    "ForEach: 'as' must be a plain string name, e.g. as: \"item\"",
                                                ))
                                            }
                                        }
                                    }
                                    _ => {
                                        return Err(self.err_at(
                                            a.line,
                                            1,
                                            "ForEach only accepts 'items' and 'as'",
                                        ))
                                    }
                                }
                            }
                            let items = items.ok_or_else(|| {
                                self.err_at(line, col, "ForEach requires items: @(list)")
                            })?;
                            elems.push(Element::ForEach {
                                items,
                                as_name: as_name.unwrap_or_else(|| "item".into()),
                                children,
                                line,
                            });
                        }
                        continue;
                    }
                }
                self.restore(m);
            }
            let w = self.parse_widget()?;
            elems.push(Element::Widget(w));
        }
        Ok(elems)
    }

    fn parse_value(&mut self) -> PResult<Value> {
        let c = self
            .peek()
            .ok_or_else(|| self.err("expected a value, found end of file"))?;
        match c {
            '"' | '\'' => self.parse_string(),
            '@' => {
                let (at_line, at_col) = self.loc();
                self.bump(); // '@'
                if self.peek() != Some('(') {
                    return Err(self.err_at(
                        at_line,
                        at_col,
                        "expected '(' after '@' — dynamic expressions look like @(count + 1)",
                    ));
                }
                let expr_line = self.line;
                let (open_line, open_col) = self.loc();
                self.bump(); // '('
                let code =
                    self.scan_lua_balanced('(', ')', open_line, open_col, "@(...) expression")?;
                if code.trim().is_empty() {
                    return Err(self.err_at(at_line, at_col, "empty @(...) expression"));
                }
                Ok(Value::Expr {
                    code,
                    line: expr_line,
                })
            }
            '#' => self.parse_color(),
            '[' => self.parse_list(),
            '-' | '0'..='9' => self.parse_number(),
            c if c.is_ascii_alphabetic() || c == '_' => {
                let (line, col) = self.loc();
                let id = self.parse_ident()?;
                match id.as_str() {
                    "true" => Ok(Value::Bool(true)),
                    "false" => Ok(Value::Bool(false)),
                    "nil" => Ok(Value::Nil),
                    _ => {
                        // A dotted identifier such as `theme.text` is almost
                        // always meant as a dynamic expression; give a hint.
                        if self.peek() == Some('.') {
                            return Err(self.err_at(
                                line,
                                col,
                                format!(
                                    "'{id}.' is not a literal; use @({id}...) for dynamic values"
                                ),
                            ));
                        }
                        Ok(Value::Ident(id))
                    }
                }
            }
            other => Err(self.err(format!(
                "expected a value, found '{other}' (strings use quotes, dynamic values use @(...))"
            ))),
        }
    }

    fn parse_list(&mut self) -> PResult<Value> {
        let (open_line, open_col) = self.loc();
        self.bump(); // '['
        let mut items = Vec::new();
        loop {
            self.skip_ws_comments()?;
            match self.peek() {
                None => return Err(self.err_at(open_line, open_col, "unclosed list: missing ']'")),
                Some(']') => {
                    self.bump();
                    break;
                }
                _ => {}
            }
            items.push(self.parse_value()?);
            self.skip_ws_comments()?;
            match self.peek() {
                Some(',') => {
                    self.bump();
                }
                Some(']') => {
                    self.bump();
                    break;
                }
                None => return Err(self.err_at(open_line, open_col, "unclosed list: missing ']'")),
                Some(other) => {
                    return Err(self.err(format!("expected ',' or ']' in list, found '{other}'")))
                }
            }
        }
        Ok(Value::List(items))
    }

    fn parse_number(&mut self) -> PResult<Value> {
        let (line, col) = self.loc();
        let mut s = String::new();
        if self.peek() == Some('-') {
            s.push('-');
            self.bump();
        }
        let mut digits = 0;
        while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
            s.push(self.bump().unwrap());
            digits += 1;
        }
        if digits == 0 {
            return Err(self.err_at(line, col, "invalid number"));
        }
        if self.peek() == Some('.') {
            s.push('.');
            self.bump();
            let mut frac = 0;
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                s.push(self.bump().unwrap());
                frac += 1;
            }
            if frac == 0 {
                return Err(self.err_at(line, col, "invalid number: expected digits after '.'"));
            }
        }
        if matches!(self.peek(), Some('e') | Some('E')) {
            s.push(self.bump().unwrap());
            if matches!(self.peek(), Some('+') | Some('-')) {
                s.push(self.bump().unwrap());
            }
            let mut exp = 0;
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                s.push(self.bump().unwrap());
                exp += 1;
            }
            if exp == 0 {
                return Err(self.err_at(line, col, "invalid number: expected exponent digits"));
            }
        }
        if matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == '_') {
            return Err(self.err_at(line, col, "invalid number: unexpected trailing characters"));
        }
        let n: f64 = s
            .parse()
            .map_err(|_| self.err_at(line, col, format!("invalid number '{s}'")))?;
        if !n.is_finite() {
            return Err(self.err_at(line, col, format!("number out of range: '{s}'")));
        }
        Ok(Value::Number(n))
    }

    fn parse_color(&mut self) -> PResult<Value> {
        let (line, col) = self.loc();
        self.bump(); // '#'
        let mut hex = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_hexdigit() {
                hex.push(c);
                self.bump();
            } else {
                break;
            }
        }
        if matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == '_') {
            return Err(self.err_at(line, col, "invalid color literal"));
        }
        let expanded = match hex.len() {
            3 | 4 => {
                let mut s = String::new();
                for c in hex.chars() {
                    s.push(c);
                    s.push(c);
                }
                s
            }
            6 | 8 => hex,
            _ => {
                return Err(self.err_at(
                    line,
                    col,
                    "color must be #RGB, #RGBA, #RRGGBB or #RRGGBBAA",
                ))
            }
        };
        Ok(Value::Color(format!("#{}", expanded.to_ascii_uppercase())))
    }

    fn parse_string(&mut self) -> PResult<Value> {
        let (line, col) = self.loc();
        // Raw triple-quoted block: no escapes and no interpolation.
        if self.starts_with("\"\"\"") {
            self.bump();
            self.bump();
            self.bump();
            let mut out = String::new();
            loop {
                if self.peek().is_none() {
                    return Err(self.err_at(line, col, "unterminated \"\"\" text block"));
                }
                if self.starts_with("\"\"\"") {
                    self.bump();
                    self.bump();
                    self.bump();
                    break;
                }
                out.push(self.bump().unwrap());
            }
            return Ok(Value::Str(out));
        }

        let quote = self.bump().unwrap(); // '"' or '\''
        let mut parts: Vec<StrPart> = Vec::new();
        let mut cur = String::new();
        loop {
            let Some(c) = self.peek() else {
                return Err(self.err_at(line, col, "unterminated string literal"));
            };
            if c == quote {
                self.bump();
                break;
            }
            if c == '\n' {
                return Err(self.err_at(
                    line,
                    col,
                    "newline in string literal (use \"\"\"...\"\"\" for raw multi-line text)",
                ));
            }
            if c == '\\' {
                let (esc_line, esc_col) = self.loc();
                self.bump();
                let Some(e) = self.bump() else {
                    return Err(self.err_at(line, col, "unterminated string literal"));
                };
                match e {
                    'n' => cur.push('\n'),
                    't' => cur.push('\t'),
                    'r' => cur.push('\r'),
                    '\\' => cur.push('\\'),
                    '"' => cur.push('"'),
                    '\'' => cur.push('\''),
                    '$' => cur.push('$'),
                    '0' => cur.push('\0'),
                    '\n' => {} // line continuation
                    'u' => {
                        if self.peek() != Some('{') {
                            return Err(self.err_at(
                                esc_line,
                                esc_col,
                                "invalid unicode escape: expected \\u{XXXX}",
                            ));
                        }
                        self.bump();
                        let mut hex = String::new();
                        while let Some(h) = self.peek() {
                            if h == '}' {
                                break;
                            }
                            if h.is_ascii_hexdigit() && hex.len() < 6 {
                                hex.push(h);
                                self.bump();
                            } else {
                                return Err(self.err_at(
                                    esc_line,
                                    esc_col,
                                    "invalid unicode escape: expected \\u{XXXX}",
                                ));
                            }
                        }
                        if self.peek() != Some('}') || hex.is_empty() {
                            return Err(self.err_at(
                                esc_line,
                                esc_col,
                                "invalid unicode escape: expected \\u{XXXX}",
                            ));
                        }
                        self.bump();
                        let code = u32::from_str_radix(&hex, 16).map_err(|_| {
                            self.err_at(esc_line, esc_col, "invalid unicode escape")
                        })?;
                        let ch = char::from_u32(code).ok_or_else(|| {
                            self.err_at(esc_line, esc_col, "invalid unicode code point")
                        })?;
                        cur.push(ch);
                    }
                    other => {
                        return Err(self.err_at(
                            esc_line,
                            esc_col,
                            format!("unknown escape sequence '\\{other}'"),
                        ))
                    }
                }
                continue;
            }
            if c == '$' && self.peek_n(1) == Some('{') {
                self.bump(); // '$'
                let expr_line = self.line;
                let (open_line, open_col) = self.loc();
                self.bump(); // '{'
                let code =
                    self.scan_lua_balanced('{', '}', open_line, open_col, "${...} interpolation")?;
                if code.trim().is_empty() {
                    return Err(self.err_at(open_line, open_col, "empty ${...} expression"));
                }
                if !cur.is_empty() {
                    parts.push(StrPart::Lit(std::mem::take(&mut cur)));
                }
                parts.push(StrPart::Expr {
                    code,
                    line: expr_line,
                });
                continue;
            }
            cur.push(self.bump().unwrap());
        }
        if parts.is_empty() {
            return Ok(Value::Str(cur));
        }
        if !cur.is_empty() {
            parts.push(StrPart::Lit(cur));
        }
        if parts.len() == 1 {
            if let StrPart::Lit(s) = &parts[0] {
                return Ok(Value::Str(s.clone()));
            }
        }
        Ok(Value::Template(parts))
    }

    fn long_bracket_level(&self) -> Option<usize> {
        if self.peek() != Some('[') {
            return None;
        }
        let mut i = self.pos + 1;
        let mut level = 0;
        while self.chars.get(i) == Some(&'=') {
            level += 1;
            i += 1;
        }
        if self.chars.get(i) == Some(&'[') {
            Some(level)
        } else {
            None
        }
    }

    fn consume_long_bracket(
        &mut self,
        level: usize,
        open_line: u32,
        open_col: u32,
        what: &str,
    ) -> PResult<()> {
        // opening: '[' '='*level '['
        for _ in 0..(level + 2) {
            self.bump();
        }
        loop {
            if self.peek().is_none() {
                return Err(self.err_at(
                    open_line,
                    open_col,
                    format!("unterminated long string inside {what}"),
                ));
            }
            if self.peek() == Some(']') {
                let mut ok = true;
                for k in 1..=level {
                    if self.peek_n(k) != Some('=') {
                        ok = false;
                        break;
                    }
                }
                if ok && self.peek_n(level + 1) == Some(']') {
                    for _ in 0..(level + 2) {
                        self.bump();
                    }
                    return Ok(());
                }
            }
            self.bump();
        }
    }

    fn consume_lua_quoted(&mut self, open_line: u32, open_col: u32, what: &str) -> PResult<()> {
        let quote = self.bump().unwrap();
        loop {
            let Some(c) = self.bump() else {
                return Err(self.err_at(
                    open_line,
                    open_col,
                    format!("unterminated string inside {what}"),
                ));
            };
            if c == quote {
                return Ok(());
            }
            if c == '\n' {
                return Err(self.err_at(
                    open_line,
                    open_col,
                    format!("unterminated string inside {what}"),
                ));
            }
            if c == '\\' {
                // Escaped character (including escaped quote and escaped newline).
                if self.bump().is_none() {
                    return Err(self.err_at(
                        open_line,
                        open_col,
                        format!("unterminated string inside {what}"),
                    ));
                }
            }
        }
    }

    /// Capture raw Lua text until the matching closing delimiter, skipping
    /// Lua comments, quoted strings and long-bracket strings. `self.pos` must
    /// be positioned immediately after the opening delimiter.
    fn scan_lua_balanced(
        &mut self,
        open: char,
        close: char,
        open_line: u32,
        open_col: u32,
        what: &str,
    ) -> PResult<String> {
        let start = self.pos;
        let mut depth = 1usize;
        loop {
            let Some(c) = self.peek() else {
                return Err(self.err_at(
                    open_line,
                    open_col,
                    format!("unclosed {what}: missing '{close}'"),
                ));
            };
            // Lua comments.
            if c == '-' && self.peek_n(1) == Some('-') {
                self.bump();
                self.bump();
                if self.peek() == Some('[') {
                    if let Some(level) = self.long_bracket_level() {
                        self.consume_long_bracket(level, open_line, open_col, what)?;
                        continue;
                    }
                }
                while let Some(ch) = self.peek() {
                    if ch == '\n' {
                        break;
                    }
                    self.bump();
                }
                continue;
            }
            // Lua short strings.
            if c == '"' || c == '\'' {
                self.consume_lua_quoted(open_line, open_col, what)?;
                continue;
            }
            // Lua long strings / long comments.
            if c == '[' {
                if let Some(level) = self.long_bracket_level() {
                    self.consume_long_bracket(level, open_line, open_col, what)?;
                    continue;
                }
            }
            if c == open {
                depth += 1;
                self.bump();
                continue;
            }
            if c == close {
                depth -= 1;
                if depth == 0 {
                    let content: String = self.chars[start..self.pos].iter().collect();
                    self.bump(); // closing delimiter
                    return Ok(content);
                }
                self.bump();
                continue;
            }
            self.bump();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_args_positional_named_and_lists() {
        let src = r#"
Page(title: "T") {
  Row(gap: 8, padding: [12, 24]) {
    Text("Hello ${name}!", size: 20, weight: 600)
    Button("Go", variant: outline, disabled: false, onTap: @(function() go() end))
  }
}
"#;
        let doc = parse(src).unwrap();
        assert_eq!(doc.view.tag, "Page");
        assert_eq!(doc.view.children.len(), 1);
        match &doc.view.children[0] {
            Element::Widget(row) => {
                assert_eq!(row.tag, "Row");
                assert_eq!(row.args.len(), 2);
                match &row.args[1].value {
                    Value::List(items) => assert_eq!(items.len(), 2),
                    other => panic!("expected list, got {other:?}"),
                }
                match &row.children[0] {
                    Element::Widget(t) => {
                        assert_eq!(t.tag, "Text");
                        assert!(matches!(t.args[0].value, Value::Template(_)));
                    }
                    other => panic!("unexpected {other:?}"),
                }
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn parses_colors_and_numbers() {
        let doc =
            parse("Page(background: #f0a) { Text(\"x\", color: #11223344, size: -1.5) }").unwrap();
        match &doc.view.args[0].value {
            Value::Color(c) => assert_eq!(c, "#FF00AA"),
            other => panic!("{other:?}"),
        }
        match &doc.view.children[0] {
            Element::Widget(t) => {
                assert!(matches!(&t.args[1].value, Value::Color(c) if c == "#11223344"));
                assert!(matches!(t.args[2].value, Value::Number(n) if n == -1.5));
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn lua_expression_scanner_skips_strings_and_comments() {
        let doc = parse(
            r#"Page { Text("x", size: @(type(")") == "string" and (1) or 2 -- ) in comment
            )) }"#,
        )
        .unwrap();
        match &doc.view.children[0] {
            Element::Widget(t) => match &t.args[1].value {
                Value::Expr { code, .. } => assert!(code.contains("type(\")\")")),
                other => panic!("{other:?}"),
            },
            _ => unreachable!(),
        }
    }

    #[test]
    fn parses_if_and_foreach() {
        let src = r#"
Page {
  If(when: @(count > 0)) {
    ForEach(items: @(items), as: "it") {
      Text("${it.name}")
    }
  }
}
"#;
        let doc = parse(src).unwrap();
        match &doc.view.children[0] {
            Element::If { children, .. } => match &children[0] {
                Element::ForEach { as_name, .. } => assert_eq!(as_name, "it"),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn script_block_preserves_lines() {
        let src = "Page {}\n\nscript {\n  local s = \"}\"\n  -- } comment\n  local t = { a = { b = 1 } }\n}\n";
        let doc = parse(src).unwrap();
        let s = doc.script.unwrap();
        assert!(s.code.contains("local s = \"}\""));
        assert!(s.code.contains("local t = { a = { b = 1 } }"));
        assert_eq!(s.start_line, 3);
    }

    #[test]
    fn reports_clear_errors_with_locations() {
        let e = parse("Page {\n  Text(\"hi\"\n}").unwrap_err();
        assert!(
            e.message.contains("unclosed argument list"),
            "{}",
            e.message
        );
        let e = parse("Page {\n  Text(\"a\", size: 12px)\n}").unwrap_err();
        assert_eq!(e.line, 2);
        assert!(e.message.contains("number"), "{}", e.message);
        let e = parse("Page { Text(\"a\", size: @) }").unwrap_err();
        assert!(e.message.contains("@("));
        let e = parse("Page { Text(\"a\", color: #12) }").unwrap_err();
        assert!(e.message.contains("color"));
        let e = parse("Page { ForEach(items: @(xs), as: \"for\") { Text(\"x\") } }").unwrap_err();
        assert!(e.message.contains("keyword"));
    }

    #[test]
    fn raw_text_block_has_no_interpolation() {
        let doc = parse("Page { Code(\"\"\"let x = ${not_an_expr};\n</div>\"\"\") }").unwrap();
        match &doc.view.children[0] {
            Element::Widget(w) => match &w.args[0].value {
                Value::Str(s) => assert!(s.contains("${not_an_expr}")),
                other => panic!("{other:?}"),
            },
            _ => unreachable!(),
        }
    }
}
