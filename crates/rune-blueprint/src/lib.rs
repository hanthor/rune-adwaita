//! Reads GTK user interface files into one tree, whichever way they were written:
//! [Blueprint](https://gnome.pages.gitlab.gnome.org/blueprint-compiler/) (`.blp`) with
//! [`parse_blueprint`], or GtkBuilder XML (`.ui`) with [`parse_ui`].
//!
//! ```
//! let doc = rune_blueprint::parse_blueprint(r#"
//!     using Gtk 4.0;
//!     using Adw 1;
//!     Adw.SwitchRow lights { title: _("_Lights"); active: true; }
//! "#).unwrap();
//! assert_eq!(doc.objects[0].class, "AdwSwitchRow");
//! assert_eq!(doc.objects[0].id.as_deref(), Some("lights"));
//! ```
//!
//! This crate only parses: it knows neither GTK's types nor how to draw them.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod blp;
mod xml;

use std::fmt;

/// A parsed file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    /// The objects at the top level, templates and menus included.
    pub objects: Vec<Object>,
}

/// One object, e.g. a widget.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Object {
    /// The C type name: `Adw.ActionRow` and `$MyRow` are `AdwActionRow` and `MyRow`. A
    /// `template` has the name of the class it defines.
    pub class: String,
    /// For a template, the class it extends.
    pub template_parent: Option<String>,
    /// The id others refer to it by.
    pub id: Option<String>,
    /// Properties, in file order, with names spelled `with-dashes`.
    pub properties: Vec<(String, Value)>,
    /// Child objects.
    pub children: Vec<Child>,
    /// Signal handlers.
    pub signals: Vec<Signal>,
    /// CSS classes.
    pub styles: Vec<String>,
    /// Strings of a `StringList`, `ComboBoxText`, or similar.
    pub items: Vec<Item>,
    /// Marks of a `Scale`.
    pub marks: Vec<Mark>,
    /// The condition of an `AdwBreakpoint`.
    pub condition: Option<String>,
    /// What an `AdwBreakpoint` changes: object id, property, value.
    pub setters: Vec<(String, String, Value)>,
    /// Layout properties for the parent, e.g. a grid's `column`.
    pub layout: Vec<(String, Value)>,
    /// Accessibility properties.
    pub accessibility: Vec<(String, Value)>,
}

/// A child and how it is attached.
#[derive(Clone, Debug, PartialEq)]
pub struct Child {
    /// The child type, e.g. `prefix` or `top`.
    pub kind: Option<String>,
    /// The child.
    pub object: Object,
}

/// `name::detail => $handler(object)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signal {
    /// The signal with its detail, e.g. `notify::active`.
    pub name: String,
    /// The function to call.
    pub handler: String,
}

/// One entry of a string list, or a dialog response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The entry's id, if it has one.
    pub id: Option<String>,
    /// The text.
    pub text: String,
    /// Flags after it: `destructive`, `suggested` or `disabled` for responses.
    pub flags: Vec<String>,
}

/// A mark on a `Scale`.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    /// Where it is.
    pub value: f64,
    /// Its text.
    pub label: Option<String>,
}

/// A property's value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Text, translatable or not.
    String(String),
    /// Any number.
    Number(f64),
    /// `true` or `false`.
    Bool(bool),
    /// `null`.
    Null,
    /// A bare word: an enum value, a flag, or another object's id.
    Ident(String),
    /// Several flags.
    Flags(Vec<String>),
    /// A list of strings.
    List(Vec<Value>),
    /// An object written in place.
    Object(Box<Object>),
    /// A binding.
    Bind(Expression),
}

impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Bool(v)
    }
}

impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Value::Number(v)
    }
}

impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::String(v.into())
    }
}

impl From<String> for Value {
    fn from(v: String) -> Self {
        Value::String(v)
    }
}

/// What a property is bound to.
#[derive(Clone, Debug, PartialEq)]
pub enum Expression {
    /// `object.property.property…`, negated for `inverted`.
    Property {
        /// The object's id, or `template`.
        object: String,
        /// The properties to follow.
        path: Vec<String>,
        /// Whether a boolean is negated.
        inverted: bool,
        /// Whether changes go both ways.
        bidirectional: bool,
    },
    /// `$function(arguments)`.
    Closure {
        /// The function.
        name: String,
        /// Its arguments.
        arguments: Vec<Expression>,
    },
    /// A fixed value.
    Literal(Box<Value>),
}

/// Why a file couldn't be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// The line, from 1.
    pub line: usize,
    /// The column, from 1.
    pub column: usize,
    /// What was wrong.
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for ParseError {}

impl Object {
    /// The value of a property in the file.
    pub fn property(&self, name: &str) -> Option<&Value> {
        self.properties
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v)
    }

    /// Runs `f` on this object and every object inside it.
    pub fn walk(&self, f: &mut impl FnMut(&Object)) {
        f(self);
        for (_, v) in &self.properties {
            match v {
                Value::Object(o) => o.walk(f),
                Value::List(l) => {
                    for v in l {
                        if let Value::Object(o) = v {
                            o.walk(f);
                        }
                    }
                }
                _ => {}
            }
        }
        for c in &self.children {
            c.object.walk(f);
        }
    }
}

/// Reads a Blueprint file.
pub fn parse_blueprint(source: &str) -> Result<Document, ParseError> {
    blp::parse(source)
}

/// Reads a GtkBuilder XML file.
pub fn parse_ui(source: &str) -> Result<Document, ParseError> {
    xml::parse(source)
}

/// Reads either, telling them apart by the first character.
pub fn parse(source: &str) -> Result<Document, ParseError> {
    if source
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('<')
    {
        parse_ui(source)
    } else {
        parse_blueprint(source)
    }
}
