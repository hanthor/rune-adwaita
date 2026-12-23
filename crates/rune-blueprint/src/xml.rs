//! GtkBuilder XML.

use roxmltree::Node;

use crate::{Child, Document, Expression, Item, Mark, Object, ParseError, Signal, Value};

type Result<T> = std::result::Result<T, ParseError>;

pub fn parse(source: &str) -> Result<Document> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let xml = roxmltree::Document::parse_with_options(source, options).map_err(|e| {
        let at = e.pos();
        ParseError {
            line: at.row as usize,
            column: at.col as usize,
            message: e.to_string(),
        }
    })?;
    let root = xml.root_element();
    if root.tag_name().name() != "interface" {
        return Err(error(root, "expected <interface>"));
    }
    let mut doc = Document::default();
    for n in elements(root) {
        match n.tag_name().name() {
            "object" | "template" => doc.objects.push(object(n)?),
            "menu" => doc.objects.push(menu(n, "GMenu")),
            _ => {}
        }
    }
    Ok(doc)
}

fn error(n: Node<'_, '_>, message: impl Into<String>) -> ParseError {
    let at = n.document().text_pos_at(n.range().start);
    ParseError {
        line: at.row as usize,
        column: at.col as usize,
        message: message.into(),
    }
}

fn elements<'a, 'i>(n: Node<'a, 'i>) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children().filter(Node::is_element)
}

fn attr(n: Node<'_, '_>, name: &str) -> Option<String> {
    n.attribute(name).map(str::to_owned)
}

fn need(n: Node<'_, '_>, name: &str) -> Result<String> {
    attr(n, name).ok_or_else(|| error(n, format!("missing {name}=\"…\"")))
}

fn content(n: Node<'_, '_>) -> String {
    n.children()
        .filter(Node::is_text)
        .filter_map(|t| t.text())
        .collect()
}

/// Property names may be written with underscores.
fn dashed(name: &str) -> String {
    name.replace('_', "-")
}

fn object(n: Node<'_, '_>) -> Result<Object> {
    let mut o = Object {
        class: need(n, "class")?,
        id: attr(n, "id"),
        ..Object::default()
    };
    if n.tag_name().name() == "template" {
        o.template_parent = attr(n, "parent");
    }
    for c in elements(n) {
        match c.tag_name().name() {
            "property" => {
                let (name, value) = property(c)?;
                o.properties.push((name, value));
            }
            "binding" => {
                let value = elements(c).next().map(expression).transpose()?;
                if let Some(e) = value {
                    o.properties
                        .push((dashed(&need(c, "name")?), Value::Bind(e)));
                }
            }
            "signal" => {
                let (name, handler) = (need(c, "name")?.replace('_', "-"), need(c, "handler")?);
                o.signals.push(Signal { name, handler });
            }
            "child" => child(c, &mut o)?,
            "style" => o.styles.extend(elements(c).filter_map(|s| attr(s, "name"))),
            "items" => o.items.extend(elements(c).map(|i| item(i, &[]))),
            "responses" => {
                for r in elements(c) {
                    let mut flags: Vec<String> = attr(r, "appearance").into_iter().collect();
                    if attr(r, "enabled").is_some_and(|e| e == "false") {
                        flags.push("disabled".into());
                    }
                    o.items.push(item(r, &flags));
                }
            }
            "marks" => {
                for m in elements(c) {
                    let value = need(m, "value")?;
                    let value = value.parse().map_err(|_| error(m, "not a number"))?;
                    let label = Some(content(m)).filter(|l| !l.trim().is_empty());
                    o.marks.push(Mark { value, label });
                }
            }
            "condition" => o.condition = Some(content(c)),
            "setter" => {
                let (object, name) = (need(c, "object")?, dashed(&need(c, "property")?));
                o.setters
                    .push((object, name, scalar(&content(c), translatable(c))));
            }
            "layout" => {
                for p in elements(c) {
                    o.layout.push(property(p)?);
                }
            }
            "accessibility" => {
                for p in elements(c) {
                    let value = scalar(&content(p), translatable(p));
                    o.accessibility.push((dashed(&need(p, "name")?), value));
                }
            }
            _ => {}
        }
    }
    Ok(o)
}

fn child(n: Node<'_, '_>, o: &mut Object) -> Result<()> {
    let kind = attr(n, "type").or_else(|| attr(n, "internal-child"));
    for c in elements(n).filter(|c| c.tag_name().name() == "object") {
        let mut object = object(c)?;
        // GtkGrid's old way to place children.
        for p in elements(n)
            .filter(|p| p.tag_name().name() == "packing")
            .flat_map(elements)
        {
            object.layout.push(property(p)?);
        }
        o.children.push(Child {
            kind: kind.clone(),
            object,
        });
    }
    Ok(())
}

fn item(n: Node<'_, '_>, flags: &[String]) -> Item {
    Item {
        id: attr(n, "id"),
        text: content(n),
        flags: flags.to_vec(),
    }
}

fn translatable(n: Node<'_, '_>) -> bool {
    n.attribute("translatable")
        .is_some_and(|t| t == "yes" || t == "true" || t == "1")
}

fn property(n: Node<'_, '_>) -> Result<(String, Value)> {
    let name = dashed(&need(n, "name")?);
    if let Some(o) = elements(n).find(|c| c.tag_name().name() == "object") {
        return Ok((name, Value::Object(Box::new(object(o)?))));
    }
    if let Some(source) = attr(n, "bind-source") {
        let flags = attr(n, "bind-flags").unwrap_or_default();
        let bind = Expression::Property {
            object: source,
            path: vec![dashed(
                &attr(n, "bind-property").unwrap_or_else(|| name.clone()),
            )],
            inverted: flags.contains("invert-boolean"),
            bidirectional: flags.contains("bidirectional"),
        };
        return Ok((name, Value::Bind(bind)));
    }
    Ok((name, scalar(&content(n), translatable(n))))
}

/// XML doesn't say what type a value has. Translatable text is certainly text; the rest is
/// whatever it looks like.
fn scalar(text: &str, translatable: bool) -> Value {
    let word = text.trim();
    if translatable || word.is_empty() || word.contains(char::is_whitespace) {
        return Value::String(text.to_owned());
    }
    match word {
        "true" | "True" | "TRUE" | "yes" => return Value::Bool(true),
        "false" | "False" | "FALSE" | "no" => return Value::Bool(false),
        _ => {}
    }
    if let Ok(n) = word.parse::<f64>()
        && n.is_finite()
    {
        return Value::Number(n);
    }
    if word.contains('|') {
        return Value::Flags(word.split('|').map(str::to_owned).collect());
    }
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if word.chars().all(plain) {
        Value::Ident(word.into())
    } else {
        Value::String(text.into())
    }
}

fn expression(n: Node<'_, '_>) -> Result<Expression> {
    Ok(match n.tag_name().name() {
        "lookup" => {
            let name = dashed(&need(n, "name")?);
            let inner = match elements(n).next() {
                Some(c) => Some(expression(c)?),
                None => None,
            };
            match inner {
                Some(Expression::Property {
                    object,
                    mut path,
                    inverted,
                    bidirectional,
                }) => {
                    path.push(name);
                    Expression::Property {
                        object,
                        path,
                        inverted,
                        bidirectional,
                    }
                }
                _ => Expression::Property {
                    object: Some(content(n).trim().to_owned())
                        .filter(|o| !o.is_empty())
                        .unwrap_or_else(|| "item".into()),
                    path: vec![name],
                    inverted: false,
                    bidirectional: false,
                },
            }
        }
        "closure" => Expression::Closure {
            name: need(n, "function")?,
            arguments: elements(n).map(expression).collect::<Result<_>>()?,
        },
        _ => {
            let text = content(n);
            // A constant without a type is the id of an object.
            if attr(n, "type").is_none() {
                Expression::Property {
                    object: text.trim().into(),
                    path: Vec::new(),
                    inverted: false,
                    bidirectional: false,
                }
            } else {
                Expression::Literal(Box::new(scalar(&text, translatable(n))))
            }
        }
    })
}

fn menu(n: Node<'_, '_>, class: &str) -> Object {
    let mut o = Object {
        class: class.into(),
        id: attr(n, "id"),
        ..Object::default()
    };
    for c in elements(n) {
        match c.tag_name().name() {
            "attribute" => {
                if let Some(name) = attr(c, "name") {
                    o.properties.push((name, Value::String(content(c))));
                }
            }
            kind @ ("section" | "submenu" | "item") => {
                o.children.push(Child {
                    kind: None,
                    object: menu(c, kind),
                });
            }
            _ => {}
        }
    }
    o
}
