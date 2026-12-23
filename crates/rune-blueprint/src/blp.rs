//! A recursive-descent parser for Blueprint.

use crate::{Child, Document, Expression, Item, Mark, Object, ParseError, Signal, Value};

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Ident(String),
    Text(String),
    Number(f64),
    Punct(&'static str),
    End,
}

struct Parser<'a> {
    source: &'a str,
    tokens: Vec<(Token, usize)>,
    at: usize,
    depth: usize,
}

type Result<T> = std::result::Result<T, ParseError>;

/// Deeper nesting than any real interface, short of what the stack can take.
const MAX_DEPTH: usize = 200;

const PUNCTUATION: [&str; 20] = [
    "=>", "::", "{", "}", "[", "]", "(", ")", "<", ">", ";", ":", ",", ".", "|", "$", "=", "!",
    "+", "-",
];

pub fn parse(source: &str) -> Result<Document> {
    let tokens = tokenize(source)?;
    let mut p = Parser {
        source,
        tokens,
        at: 0,
        depth: 0,
    };
    let mut doc = Document::default();
    while p.peek() != &Token::End {
        if p.eat_word("using") {
            p.class()?;
            if !matches!(p.next(), Token::Number(_)) {
                return Err(p.expected("a version"));
            }
            p.expect(";")?;
        } else if p.eat_word("translation-domain") {
            p.text()?;
            p.expect(";")?;
        } else if p.eat_word("template") {
            // `template $Name : Parent {`, and the older `template Name : Parent {`.
            let class = p.class()?;
            let template_parent = if p.eat(":") { Some(p.class()?) } else { None };
            let object = Object {
                class,
                template_parent,
                ..Object::default()
            };
            doc.objects.push(p.body(object)?);
        } else if p.eat_word("menu") {
            doc.objects.push(p.menu("GMenu")?);
        } else {
            doc.objects.push(p.object()?);
            p.eat(";");
        }
    }
    Ok(doc)
}

fn error(source: &str, at: usize, message: impl Into<String>) -> ParseError {
    let before = &source[..at.min(source.len())];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    ParseError {
        line,
        column,
        message: message.into(),
    }
}

fn tokenize(source: &str) -> Result<Vec<(Token, usize)>> {
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(c) = source[at..].chars().next() {
        let rest = &source[at..];
        let start = at;
        if c.is_whitespace() || c == '\u{feff}' {
            at += c.len_utf8();
        } else if rest.starts_with("//") {
            at += rest.find('\n').unwrap_or(rest.len());
        } else if rest.starts_with("/*") {
            let end = rest
                .find("*/")
                .ok_or_else(|| error(source, at, "unclosed comment"))?;
            at += end + 2;
        } else if c == '"' || c == '\'' {
            let (text, len) = quoted(rest, c).map_err(|m| error(source, at, m))?;
            tokens.push((Token::Text(text), start));
            at += len;
        } else if c.is_ascii_digit() {
            let len = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_'))
                .unwrap_or(rest.len());
            let word = rest[..len].replace('_', "");
            let number = match word.strip_prefix("0x") {
                Some(hex) => u64::from_str_radix(hex, 16).ok().map(|n| n as f64),
                None => word.parse().ok(),
            };
            let number = number.ok_or_else(|| error(source, at, "not a number"))?;
            tokens.push((Token::Number(number), start));
            at += len;
        } else if c.is_alphabetic() || c == '_' {
            let len = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'))
                .unwrap_or(rest.len());
            tokens.push((Token::Ident(rest[..len].to_owned()), start));
            at += len;
        } else if let Some(p) = PUNCTUATION.iter().find(|p| rest.starts_with(**p)) {
            tokens.push((Token::Punct(p), start));
            at += p.len();
        } else {
            return Err(error(source, at, format!("unexpected “{c}”")));
        }
    }
    tokens.push((Token::End, source.len()));
    Ok(tokens)
}

/// The text of a quoted string and the bytes it spans.
fn quoted(rest: &str, quote: char) -> std::result::Result<(String, usize), &'static str> {
    let mut text = String::new();
    let mut chars = rest.char_indices().skip(1);
    while let Some((i, c)) = chars.next() {
        if c == quote {
            return Ok((text, i + 1));
        }
        if c != '\\' {
            text.push(c);
            continue;
        }
        match chars.next().map(|(_, c)| c) {
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some('\n') => {}
            Some(c) => text.push(c),
            None => break,
        }
    }
    Err("unclosed string")
}

impl Parser<'_> {
    fn peek(&self) -> &Token {
        &self.tokens[self.at].0
    }

    fn peek_at(&self, ahead: usize) -> &Token {
        &self.tokens[(self.at + ahead).min(self.tokens.len() - 1)].0
    }

    fn next(&mut self) -> Token {
        let token = self.peek().clone();
        self.at = (self.at + 1).min(self.tokens.len() - 1);
        token
    }

    fn is(&self, p: &str) -> bool {
        matches!(self.peek(), Token::Punct(q) if *q == p)
    }

    fn is_at(&self, ahead: usize, p: &str) -> bool {
        matches!(self.peek_at(ahead), Token::Punct(q) if *q == p)
    }

    fn eat(&mut self, p: &str) -> bool {
        let found = self.is(p);
        if found {
            self.next();
        }
        found
    }

    fn eat_word(&mut self, word: &str) -> bool {
        // A keyword is followed by what it introduces, never by `:`, `.` or `{`, which would
        // make it a property, a namespace or a class.
        let found = matches!(self.peek(), Token::Ident(w) if w == word)
            && !(self.is_at(1, ":") || self.is_at(1, ".") || self.is_at(1, "{"));
        if found {
            self.next();
        }
        found
    }

    fn error(&self, message: impl Into<String>) -> ParseError {
        error(self.source, self.tokens[self.at].1, message)
    }

    fn expected(&self, what: &str) -> ParseError {
        self.error(format!("expected {what}"))
    }

    fn expect(&mut self, p: &str) -> Result<()> {
        if self.eat(p) {
            Ok(())
        } else {
            Err(self.expected(&format!("“{p}”")))
        }
    }

    fn ident(&mut self) -> Result<String> {
        match self.peek() {
            Token::Ident(_) => match self.next() {
                Token::Ident(word) => Ok(word),
                _ => unreachable!("peeked an identifier"),
            },
            _ => Err(self.expected("a name")),
        }
    }

    /// `Box`, `Adw.Clamp`, `.GtkBox` or `$Mine`, as a C type name.
    fn class(&mut self) -> Result<String> {
        if self.eat("$") || self.eat(".") {
            return self.ident();
        }
        let first = self.ident()?;
        if self.eat(".") {
            let name = self.ident()?;
            // GLib and GObject types are spelled with a plain G.
            let namespace = match first.as_str() {
                "Gio" | "GLib" | "GObject" => "G",
                other => other,
            };
            return Ok(format!("{namespace}{name}"));
        }
        Ok(format!("Gtk{first}"))
    }

    /// `_("…")`, `C_("context", "…")` or `"…"`.
    fn text(&mut self) -> Result<String> {
        match self.peek().clone() {
            Token::Text(text) => {
                self.next();
                Ok(text)
            }
            Token::Ident(w) if (w == "_" || w == "C_") && self.is_at(1, "(") => {
                self.next();
                self.next();
                let mut text = self.text()?;
                if w == "C_" {
                    self.expect(",")?;
                    text = self.text()?;
                }
                self.expect(")")?;
                Ok(text)
            }
            _ => Err(self.expected("text")),
        }
    }

    fn is_text(&self) -> bool {
        match self.peek() {
            Token::Text(_) => true,
            Token::Ident(w) => (w == "_" || w == "C_") && self.is_at(1, "("),
            _ => false,
        }
    }

    /// `Class id {`, `Class {`.
    fn object(&mut self) -> Result<Object> {
        let class = self.class()?;
        let id = if self.is("{") {
            None
        } else {
            Some(self.ident()?)
        };
        self.body(Object {
            class,
            id,
            ..Object::default()
        })
    }

    /// Whether an object starts here, rather than a property or an extension.
    fn at_object(&self) -> bool {
        let after = match self.peek() {
            Token::Punct("$" | ".") => 2,
            Token::Ident(w) if self.is_at(1, ".") && w != "template" => 3,
            Token::Ident(_) => 1,
            _ => return false,
        };
        self.is_at(after, "{")
            || (matches!(self.peek_at(after), Token::Ident(_)) && self.is_at(after + 1, "{"))
    }

    fn body(&mut self, mut o: Object) -> Result<Object> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.error("nested too deeply"));
        }
        self.expect("{")?;
        while !self.eat("}") {
            self.member(&mut o)?;
        }
        self.depth -= 1;
        Ok(o)
    }

    fn member(&mut self, o: &mut Object) -> Result<()> {
        if self.eat("[") {
            let mut kind = self.ident()?;
            // `[internal-child entry]`, `[action response=ok]`.
            while !self.eat("]") {
                match self.next() {
                    Token::Ident(w) if kind == "internal-child" => kind = w,
                    Token::End => return Err(self.expected("“]”")),
                    _ => {}
                }
            }
            let object = self.object()?;
            self.eat(";");
            o.children.push(Child {
                kind: Some(kind),
                object,
            });
            return Ok(());
        }
        let Token::Ident(name) = self.peek().clone() else {
            if self.is("$") {
                let object = self.object()?;
                o.children.push(Child { kind: None, object });
                return Ok(());
            }
            return Err(self.expected("a property, signal or child"));
        };
        if self.is_at(1, "[") || self.is_at(1, "(") {
            self.next();
            return self.list_extension(&name, o);
        }
        if self.is_at(1, "{") && name.chars().next().is_some_and(char::is_lowercase) {
            self.next();
            return self.block_extension(&name, o);
        }
        if self.is_at(1, "=>") || self.is_at(1, "::") {
            return self.signal(o);
        }
        if self.is_at(1, ":") {
            self.next();
            self.next();
            let value = self.value()?;
            self.expect(";")?;
            o.properties.push((name, value));
            return Ok(());
        }
        // `property bind other.property;`, the older spelling of bindings.
        if matches!(self.peek_at(1), Token::Ident(w) if w == "bind") {
            self.next();
            let value = self.value()?;
            self.expect(";")?;
            o.properties.push((name, value));
            return Ok(());
        }
        if self.at_object() {
            let object = self.object()?;
            self.eat(";");
            o.children.push(Child { kind: None, object });
            return Ok(());
        }
        Err(self.expected("a property, signal or child"))
    }

    fn signal(&mut self, o: &mut Object) -> Result<()> {
        let mut name = self.ident()?;
        if self.eat("::") {
            name = format!("{name}::{}", self.ident()?);
        }
        self.expect("=>")?;
        self.eat("$");
        let handler = self.ident()?;
        while !self.eat(";") {
            if self.next() == Token::End {
                return Err(self.expected("“;”"));
            }
        }
        o.signals.push(Signal { name, handler });
        Ok(())
    }

    /// `name [ … ]` and `name ( … )`.
    fn list_extension(&mut self, name: &str, o: &mut Object) -> Result<()> {
        if name == "condition" {
            self.expect("(")?;
            o.condition = Some(self.text()?);
            return self.expect(")");
        }
        self.expect("[")?;
        while !self.eat("]") {
            match name {
                "styles" => o.styles.push(self.text()?),
                "marks" => o.marks.push(self.mark()?),
                "strings" | "items" | "responses" => o.items.push(self.item()?),
                _ => {
                    // Something this crate has no field for, such as `widgets` or `mime-types`.
                    self.skip()?;
                    continue;
                }
            }
            if !self.is("]") {
                self.expect(",")?;
            }
        }
        self.eat(";");
        Ok(())
    }

    /// Skips one token, or everything in one pair of brackets.
    fn skip(&mut self) -> Result<()> {
        let close = match self.next() {
            Token::Punct("{") => "}",
            Token::Punct("[") => "]",
            Token::Punct("(") => ")",
            Token::End => return Err(self.expected("a closing bracket")),
            _ => return Ok(()),
        };
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.error("nested too deeply"));
        }
        while !self.eat(close) {
            self.skip()?;
        }
        self.depth -= 1;
        Ok(())
    }

    /// `mark (-1, bottom, _("Slow"))`.
    fn mark(&mut self) -> Result<Mark> {
        self.ident()?;
        self.expect("(")?;
        let value = self.number()?;
        let mut label = None;
        while self.eat(",") {
            if self.is_text() {
                label = Some(self.text()?);
            } else {
                self.ident()?;
            }
        }
        self.expect(")")?;
        Ok(Mark { value, label })
    }

    /// `"text"`, `id: "text"`, and a response's flags after it.
    fn item(&mut self) -> Result<Item> {
        let id = match self.peek().clone() {
            Token::Ident(id) if self.is_at(1, ":") => {
                self.next();
                self.next();
                Some(id)
            }
            Token::Text(id) if self.is_at(1, ":") => {
                self.next();
                self.next();
                Some(id)
            }
            _ => None,
        };
        let text = self.text()?;
        let mut flags = Vec::new();
        while let Token::Ident(flag) = self.peek().clone() {
            self.next();
            flags.push(flag);
        }
        Ok(Item { id, text, flags })
    }

    /// `name { … }` where `name` isn't a class.
    fn block_extension(&mut self, name: &str, o: &mut Object) -> Result<()> {
        if name == "item" || name == "section" || name == "submenu" {
            return Err(self.error(format!("“{name}” belongs in a menu")));
        }
        if !matches!(name, "layout" | "accessibility" | "setters") {
            return self.skip();
        }
        self.expect("{")?;
        while !self.eat("}") {
            let mut target = self.ident()?;
            let mut property = None;
            if self.eat(".") {
                property = Some(self.ident()?);
            }
            self.expect(":")?;
            // `labelled-by: [a, b]`.
            let value = self.value()?;
            self.expect(";")?;
            match (name, property) {
                ("setters", Some(property)) => {
                    o.setters
                        .push((std::mem::take(&mut target), property, value));
                }
                ("layout", _) => o.layout.push((target, value)),
                _ => o.accessibility.push((target, value)),
            }
        }
        Ok(())
    }

    /// A menu, section, submenu or item, with nested ones as children.
    fn menu(&mut self, class: &str) -> Result<Object> {
        let id = if self.is("{") {
            None
        } else {
            Some(self.ident()?)
        };
        let mut o = Object {
            class: class.into(),
            id,
            ..Object::default()
        };
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.error("nested too deeply"));
        }
        self.expect("{")?;
        while !self.eat("}") {
            let name = self.ident()?;
            if self.eat(":") {
                let value = self.value()?;
                self.expect(";")?;
                o.properties.push((name, value));
                continue;
            }
            let object = match name.as_str() {
                "section" => self.menu("section")?,
                "submenu" => self.menu("submenu")?,
                "item" if self.is("(") => self.short_item()?,
                "item" => self.menu("item")?,
                _ => return Err(self.expected("“section”, “submenu” or “item”")),
            };
            o.children.push(Child { kind: None, object });
        }
        self.depth -= 1;
        Ok(o)
    }

    /// `item (_("Label"), "action", "icon")`.
    fn short_item(&mut self) -> Result<Object> {
        let mut o = Object {
            class: "item".into(),
            ..Object::default()
        };
        self.expect("(")?;
        for name in ["label", "action", "icon"] {
            if self.is(")") {
                break;
            }
            o.properties
                .push((name.into(), Value::String(self.text()?)));
            self.eat(",");
        }
        self.expect(")")?;
        self.eat(";");
        Ok(o)
    }

    fn number(&mut self) -> Result<f64> {
        let sign = if self.eat("-") {
            -1.0
        } else {
            self.eat("+");
            1.0
        };
        match self.next() {
            Token::Number(n) => Ok(sign * n),
            _ => Err(self.expected("a number")),
        }
    }

    fn value(&mut self) -> Result<Value> {
        if self.is_text() {
            return Ok(Value::String(self.text()?));
        }
        if self.is("-") || self.is("+") || matches!(self.peek(), Token::Number(_)) {
            return Ok(Value::Number(self.number()?));
        }
        if self.eat("[") {
            let mut list = Vec::new();
            while !self.eat("]") {
                list.push(self.value()?);
                if !self.is("]") {
                    self.expect(",")?;
                }
            }
            return Ok(Value::List(list));
        }
        if self.at_object() {
            return Ok(Value::Object(Box::new(self.object()?)));
        }
        if self.eat_word("bind") || self.eat_word("expr") {
            // Older files write `bind-property`, or put the flags after the path.
            return Ok(Value::Bind(self.expression()?));
        }
        let word = self.ident()?;
        match word.as_str() {
            "true" | "yes" => return Ok(Value::Bool(true)),
            "false" | "no" => return Ok(Value::Bool(false)),
            "null" => return Ok(Value::Null),
            "typeof" => {
                let close = if self.eat("<") {
                    ">"
                } else {
                    self.expect("(")?;
                    ")"
                };
                let class = self.class()?;
                self.expect(close)?;
                return Ok(Value::Ident(class));
            }
            _ => {}
        }
        if !self.is("|") {
            return Ok(Value::Ident(word));
        }
        let mut flags = vec![word];
        while self.eat("|") {
            flags.push(self.ident()?);
        }
        Ok(Value::Flags(flags))
    }

    fn expression(&mut self) -> Result<Expression> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.error("nested too deeply"));
        }
        let invert = self.eat("!");
        let mut e = if self.eat("(") {
            let e = self.expression()?;
            self.expect(")")?;
            e
        } else if self.eat("$") {
            let name = self.ident()?;
            self.expect("(")?;
            let mut arguments = Vec::new();
            while !self.eat(")") {
                arguments.push(self.expression()?);
                if !self.is(")") {
                    self.expect(",")?;
                }
            }
            Expression::Closure { name, arguments }
        } else if matches!(self.peek(), Token::Ident(w) if w != "_" && w != "C_")
            && !matches!(self.peek(), Token::Ident(w) if ["true", "false", "null"].contains(&w.as_str()))
        {
            let object = self.ident()?;
            let (path, inverted, bidirectional) = (Vec::new(), false, false);
            Expression::Property {
                object,
                path,
                inverted,
                bidirectional,
            }
        } else {
            Expression::Literal(Box::new(self.value()?))
        };
        loop {
            if self.eat(".") {
                let next = self.ident()?;
                if let Expression::Property { path, .. } = &mut e {
                    path.push(next);
                }
            } else if self.eat_word("as") {
                // A cast changes nothing without GTK's types.
                let close = if self.eat("<") {
                    ">"
                } else {
                    self.expect("(")?;
                    ")"
                };
                self.class()?;
                self.expect(close)?;
            } else {
                break;
            }
        }
        while let Token::Ident(flag) = self.peek().clone() {
            self.next();
            if let Expression::Property {
                inverted,
                bidirectional,
                ..
            } = &mut e
            {
                *inverted |= flag == "inverted";
                *bidirectional |= flag == "bidirectional";
            }
        }
        if invert && let Expression::Property { inverted, .. } = &mut e {
            *inverted = !*inverted;
        }
        self.depth -= 1;
        Ok(e)
    }
}
