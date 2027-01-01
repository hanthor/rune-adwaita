//! Interfaces from Blueprint and GtkBuilder files, for bringing GTK apps over.
//!
//! A [`Ui`] is a widget tree read from `.blp` or `.ui` files. As in GTK, the widgets keep
//! their own state: the app reads and changes properties by object id, and hears the signal
//! handlers the file names. Bindings, templates, breakpoints, `activatable-widget` and
//! navigation actions work without code.
//!
//! ```no_run
//! use adw::prelude::*;
//! use adw::ui::{Signal, Ui, UiApp};
//!
//! struct Hello { ui: Ui }
//!
//! impl UiApp for Hello {
//!     fn ui(&mut self) -> &mut Ui { &mut self.ui }
//!
//!     fn signal(&mut self, signal: &Signal, ev: &mut Event<'_>) {
//!         if signal.handler == "on_greet" {
//!             let name = self.ui.string("name", "text");
//!             ev.toast(format!("Hello, {name}"));
//!         }
//!     }
//! }
//!
//! impl App for Hello {
//!     fn view(&self, _: &ViewCx) -> Window<Self> { self.ui.window("HelloWindow") }
//! }
//!
//! fn main() {
//!     let ui = Ui::parse([r#"
//!         using Gtk 4.0;
//!         using Adw 1;
//!         template $HelloWindow: Adw.ApplicationWindow {
//!           title: _("Hello");
//!           content: Adw.ToolbarView {
//!             [top] Adw.HeaderBar {}
//!             content: Adw.PreferencesPage {
//!               Adw.PreferencesGroup {
//!                 Adw.EntryRow name { title: _("Name"); }
//!                 Adw.ButtonRow { title: _("_Greet"); activated => $on_greet(); }
//!               }
//!             };
//!           };
//!         }
//!     "#]).unwrap();
//!     Application::new("org.example.Hello", "Hello").run(|_| Hello { ui });
//! }
//! ```
//!
//! [`Ui::unsupported`] lists what a file uses that this can't show yet.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use rune_blueprint::{Document, Expression, Item, Mark, Object};
pub use rune_blueprint::{ParseError, Value};

use rune::{Align, El, GridTrack, col, el, row, text};

use crate::app::{App, Build, Event, Shell};
use crate::button::{Button, ButtonStyle};
use crate::controls::{Choice, ToggleGroup};
use crate::dialog::{AlertDialog, Dialog, ResponseStyle};
use crate::icon::symbolic;
use crate::page::{PreferencesGroup, banner};
use crate::rows::{
    ActionRow, ButtonRow, ComboRow, EntryRow, ExpanderRow, Row, RowInfo, SpinRow, SwitchRow,
};
use crate::status::StatusPage;
use crate::style::{CARD_RADIUS, Style, clamped};
use crate::widgets::{
    Avatar, Carousel, CheckButton, Entry, LabelStyle, Menu, MenuButton, ProgressBar, ShortcutLabel,
    Slider, Spinner, Switch, TabBar, View, ViewSwitcher, Widget,
};
use crate::window::{HeaderBar, Window, window_title};

/// An app whose interface comes from a [`Ui`].
pub trait UiApp: App {
    /// The interface.
    fn ui(&mut self) -> &mut Ui;

    /// Hears the signal handlers and actions the files name.
    fn signal(&mut self, _signal: &Signal, _ev: &mut Event<'_>) {}
}

/// Something that happened to a widget.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signal {
    /// The handler's name in the file, or an action such as `app.quit`.
    pub handler: String,
    /// The object's id, or its class when it has none.
    pub object: String,
    /// The signal, e.g. `clicked` or `notify::active`; `action` for an action.
    pub name: String,
    /// An action's target, the response of a dialog, or the item of a sidebar, as a name for
    /// [`Ui::get`].
    pub detail: Option<String>,
}

type NodeId = usize;

#[derive(Clone, Default)]
struct Node {
    /// The class the file names, and the ones its templates extend, ending with a GTK one.
    classes: Vec<String>,
    id: Option<String>,
    key: String,
    /// Values with the scope their ids belong to.
    props: HashMap<String, (Value, usize)>,
    slots: HashMap<String, NodeId>,
    children: Vec<(Option<String>, NodeId)>,
    signals: Vec<rune_blueprint::Signal>,
    styles: Vec<String>,
    items: Vec<Item>,
    marks: Vec<Mark>,
    condition: Option<String>,
    setters: Vec<(String, String, Value)>,
    layout: Vec<(String, Value)>,
    scope: usize,
    parent: Option<NodeId>,
    removed: bool,
}

#[derive(Clone, Default)]
struct Tree {
    nodes: Vec<Node>,
    /// Object ids, per file or template instance.
    scopes: Vec<HashMap<String, NodeId>>,
    roots: Vec<NodeId>,
    keys: HashSet<String>,
}

type Templates = Rc<HashMap<String, Rc<Object>>>;
type Properties = HashMap<(NodeId, String), Value>;
type Closure = Rc<dyn Fn(&[Value]) -> Value>;
type Painter = Rc<dyn Fn(&Painted<'_>) -> El>;
type StyleClass = Rc<dyn Fn(&Style, El) -> El>;

/// What a [`Ui::painter`] draws from: the look of the frame and the object's properties.
pub struct Painted<'a> {
    /// The look of this frame.
    pub style: Style,
    painting: &'a Painting,
    node: NodeId,
}

impl Painted<'_> {
    /// A property of the object, as the file or the app last set it.
    pub fn get(&self, property: &str) -> Option<Value> {
        self.painting.get(self.node, property)
    }

    /// A text property, or empty.
    pub fn string(&self, property: &str) -> String {
        self.painting.string(self.node, property)
    }

    /// A number property, or `default`.
    pub fn number(&self, property: &str, default: f64) -> f64 {
        self.painting.num(self.node, property, default)
    }

    /// A true-or-false property, or `default`.
    pub fn bool(&self, property: &str, default: bool) -> bool {
        self.painting.flag(self.node, property, default)
    }
}

/// A widget tree read from Blueprint or GtkBuilder files.
#[derive(Clone, Default)]
pub struct Ui {
    tree: Rc<Tree>,
    templates: Templates,
    /// What changed since the files.
    changed: Rc<Properties>,
    closures: HashMap<String, Closure>,
    painters: HashMap<String, Painter>,
    css: HashMap<String, StyleClass>,
    /// The dialogs showing, oldest first.
    open: Vec<NodeId>,
    translator: Option<Translator>,
}

type Translator = Rc<dyn Fn(&str) -> Option<String>>;

/// How wide GTK takes a letter to be for `max-width-chars`, of the size of the font.
const CHAR_WIDTH: f32 = 0.6;

/// The property that has what `accessibility { label: … }` says in a file. An app can set it too.
const ACCESSIBLE_LABEL: &str = "accessible-label";

/// The properties whose text in a file is shown to people, and so is translated.
const TRANSLATED: [&str; 8] = [
    ACCESSIBLE_LABEL,
    "button-label",
    "description",
    "label",
    "placeholder-text",
    "subtitle",
    "title",
    "tooltip-text",
];

impl Ui {
    /// Reads the files of an app, given as text. A template in one can be used in the others.
    pub fn parse<'a>(sources: impl IntoIterator<Item = &'a str>) -> Result<Self, ParseError> {
        let docs: Result<Vec<_>, _> = sources.into_iter().map(rune_blueprint::parse).collect();
        Ok(Self::from_documents(docs?))
    }

    /// Builds the tree of files that are already parsed.
    pub fn from_documents(docs: Vec<Document>) -> Self {
        let mut templates = HashMap::new();
        for o in docs.iter().flat_map(|d| &d.objects) {
            if o.template_parent.is_some() {
                templates.insert(o.class.clone(), Rc::new(o.clone()));
            }
        }
        let templates = Rc::new(templates);
        let mut builder = TreeBuilder {
            tree: Tree::default(),
            templates: templates.clone(),
            within: Vec::new(),
        };
        for doc in &docs {
            // The ids of a file outside its template, such as menus, are seen from inside it.
            let scope = builder.scope(HashMap::new());
            let (parts, templates): (Vec<_>, Vec<_>) = doc
                .objects
                .iter()
                .partition(|o| o.template_parent.is_none());
            for o in parts.into_iter().chain(templates) {
                let node = builder.object(o, scope, None);
                builder.tree.roots.push(node);
            }
        }
        Ui {
            tree: Rc::new(builder.tree),
            templates,
            ..Self::default()
        }
    }

    /// Translates the text the files give for labels, titles and the like, as `gettext` does
    /// for a GTK app. Text set by code is left alone, since the app translates it itself.
    /// Returning `None` keeps the text of the file.
    pub fn translate(&mut self, translator: impl Fn(&str) -> Option<String> + 'static) {
        self.translator = Some(Rc::new(translator));
    }

    /// The translation of the text a file gives this property, when there is one.
    fn translation(&self, n: NodeId, property: &str) -> Option<String> {
        let translator = self.translator.as_ref()?;
        if !TRANSLATED.contains(&property) || self.changed.contains_key(&(n, property.to_owned())) {
            return None;
        }
        match self.tree.nodes[n].props.get(property) {
            Some((Value::String(text), _)) => translator(text),
            _ => None,
        }
    }

    /// Computes `$name(…)` in bindings.
    pub fn closure(mut self, name: &str, f: impl Fn(&[Value]) -> Value + 'static) -> Self {
        self.closures.insert(name.into(), Rc::new(f));
        self
    }

    /// Draws a widget class of the app's own, for what its C, Python or Vala code used to draw.
    /// A press on it reaches [`UiApp::signal`] as `pressed`, with the class as the handler and
    /// where it was, from the object's top left, in its `pressed-x` and `pressed-y`, and its size
    /// then in `width` and `height`.
    pub fn painter(mut self, class: &str, f: impl Fn(&Painted<'_>) -> El + 'static) -> Self {
        self.painters.insert(class.into(), Rc::new(f));
        self
    }

    /// Draws a style class of the app's own on the widgets that have it, for what its
    /// stylesheet used to do.
    pub fn css_class(mut self, class: &str, f: impl Fn(&Style, El) -> El + 'static) -> Self {
        self.css.insert(class.into(), Rc::new(f));
        self
    }

    /// The object with this id, or the first of this class. `id/inner` finds `inner` in the
    /// template that `id` is an instance of.
    fn find(&self, name: &str) -> Option<NodeId> {
        let mut parts = name.split('/');
        let first = parts.next()?;
        let named = |n: &Node| n.id.as_deref() == Some(first);
        let nodes = &self.tree.nodes;
        let mut at = nodes
            .iter()
            .position(named)
            .or_else(|| {
                nodes
                    .iter()
                    .position(|n| !n.removed && n.classes.iter().any(|c| c == first))
            })
            .or_else(|| nodes.iter().position(|n| n.key == first))?;
        for part in parts {
            at = nodes.iter().position(|n| {
                n.id.as_deref() == Some(part)
                    && self.tree.scopes[n.scope].get("template") == Some(&at)
            })?;
        }
        Some(at)
    }

    /// Adds an object of `class`, usually a template, to the end of `parent`, such as a row to
    /// a list. It goes by `id` from then on.
    pub fn append(&mut self, parent: &str, class: &str, id: &str) {
        let Some(parent) = self.find(parent) else {
            return;
        };
        let mut tree = std::mem::take(&mut self.tree);
        let mut builder = TreeBuilder {
            tree: std::mem::take(Rc::make_mut(&mut tree)),
            templates: self.templates.clone(),
            within: Vec::new(),
        };
        let o = Object {
            class: class.into(),
            id: Some(id.into()),
            ..Object::default()
        };
        let scope = builder.scope(HashMap::new());
        let node = builder.object(&o, scope, Some(parent));
        builder.tree.nodes[parent].children.push((None, node));
        self.tree = Rc::new(builder.tree);
    }

    /// Has `parent` show exactly `children`, in this order: what the sort and filter functions
    /// of a GTK list do. The others keep their state, and come back when they are named again.
    pub fn arrange<S: AsRef<str>>(&mut self, parent: &str, children: impl IntoIterator<Item = S>) {
        let Some(parent) = self.find(parent) else {
            return;
        };
        let children = children.into_iter();
        let found: Vec<_> = children.filter_map(|c| self.find(c.as_ref())).collect();
        let tree = Rc::make_mut(&mut self.tree);
        for child in &found {
            tree.nodes[*child].parent = Some(parent);
        }
        let children = &mut tree.nodes[parent].children;
        children.retain(|(kind, _)| kind.is_some());
        children.extend(found.into_iter().map(|c| (None, c)));
    }

    /// Has `signal` of `object` reach [`UiApp::signal`] with `handler`, as if the file named it:
    /// what GTK code does with `g_signal_connect`.
    pub fn connect(&mut self, object: &str, signal: &str, handler: &str) {
        let Some(node) = self.find(object) else {
            return;
        };
        let signals = &mut Rc::make_mut(&mut self.tree).nodes[node].signals;
        signals.push(rune_blueprint::Signal {
            name: signal.into(),
            handler: handler.into(),
        });
    }

    /// Gives an object a style class (`gtk_widget_add_css_class`).
    pub fn add_css_class(&mut self, object: &str, class: &str) {
        self.remove_css_class(object, class);
        if let Some(node) = self.find(object) {
            let styles = &mut Rc::make_mut(&mut self.tree).nodes[node].styles;
            styles.push(class.into());
        }
    }

    /// Takes a style class from an object (`gtk_widget_remove_css_class`).
    pub fn remove_css_class(&mut self, object: &str, class: &str) {
        let has = |n: &NodeId| self.tree.nodes[*n].styles.iter().any(|s| s == class);
        if let Some(node) = self.find(object).filter(has) {
            let styles = &mut Rc::make_mut(&mut self.tree).nodes[node].styles;
            styles.retain(|s| s != class);
        }
    }

    /// Whether an object has a style class.
    pub fn has_css_class(&self, object: &str, class: &str) -> bool {
        self.find(object)
            .is_some_and(|n| self.tree.nodes[n].styles.iter().any(|s| s == class))
    }

    /// The key of the object's element, which is its id unless another object has the same one.
    /// Text fields take the focus at this key with `-entry` added.
    pub fn key(&self, object: &str) -> Option<String> {
        Some(self.tree.nodes[self.find(object)?].key.clone())
    }

    /// Takes an object out of its parent.
    pub fn remove(&mut self, object: &str) {
        let Some(node) = self.find(object) else {
            return;
        };
        let tree = Rc::make_mut(&mut self.tree);
        if let Some(parent) = tree.nodes[node].parent {
            tree.nodes[parent].children.retain(|(_, c)| *c != node);
        }
        let node = &mut tree.nodes[node];
        node.id = None;
        node.removed = true;
        tree.keys.remove(&std::mem::take(&mut node.key));
    }

    /// The names of all objects of a class, in file order.
    pub fn instances(&self, class: &str) -> Vec<String> {
        let nodes = self.tree.nodes.iter().filter(|n| !n.removed);
        let named = nodes.filter(|n| n.classes.iter().any(|c| c == class));
        named.map(|n| n.key.clone()).collect()
    }

    /// Whether there is an object with this id or class.
    pub fn has(&self, object: &str) -> bool {
        self.find(object).is_some()
    }

    /// A property's current value, with bindings followed.
    pub fn get(&self, object: &str, property: &str) -> Option<Value> {
        self.value(self.find(object)?, property, &HashMap::new(), 0)
    }

    /// Changes a property. Unknown objects are ignored.
    pub fn set(&mut self, object: &str, property: &str, value: impl Into<Value>) {
        if let Some(node) = self.find(object) {
            self.set_node(node, property, value.into());
        }
    }

    /// Makes a property hold another object, such as the `content` of a split view.
    pub fn set_object(&mut self, object: &str, property: &str, value: &str) {
        if let (Some(node), Some(value)) = (self.find(object), self.find(value)) {
            self.set_node(node, property, Value::Ident(format!("#{value}")));
        }
    }

    /// A boolean property; false when it isn't set.
    pub fn bool(&self, object: &str, property: &str) -> bool {
        matches!(self.get(object, property), Some(Value::Bool(true)))
    }

    /// A text property; empty when it isn't set.
    pub fn string(&self, object: &str, property: &str) -> String {
        self.get(object, property)
            .map(|v| plain(&v))
            .unwrap_or_default()
    }

    /// A number property; 0 when it isn't set.
    pub fn number(&self, object: &str, property: &str) -> f64 {
        self.get(object, property)
            .and_then(|v| number(&v))
            .unwrap_or(0.0)
    }

    /// Shows a dialog from the files over the window.
    pub fn present(&mut self, object: &str) {
        if let Some(node) = self.find(object).filter(|n| !self.open.contains(n)) {
            self.open.push(node);
        }
    }

    /// Fills a drop-down such as an `AdwComboRow` with strings.
    pub fn set_strings<S: Into<String>>(
        &mut self,
        object: &str,
        strings: impl IntoIterator<Item = S>,
    ) {
        let strings = strings
            .into_iter()
            .map(|s| Value::String(s.into()))
            .collect();
        self.set(object, "strings", Value::List(strings));
    }

    /// Closes a dialog.
    pub fn close(&mut self, object: &str) {
        let node = self.find(object);
        self.open.retain(|n| Some(*n) != node);
    }

    /// The first template or object that can fill a window.
    pub fn main_object(&self) -> Option<String> {
        let shown = |n: &&NodeId| {
            let node = &self.tree.nodes[**n];
            supported(node.base()) && node.base() != "GMenu"
        };
        let root = self.tree.roots.iter().find(shown)?;
        let node = &self.tree.nodes[*root];
        Some(node.id.clone().unwrap_or_else(|| node.classes[0].clone()))
    }

    /// The classes these files use that can't be shown: neither known here, nor extended from
    /// one that is, nor given a [`painter`](Self::painter).
    pub fn unsupported(&self) -> BTreeSet<String> {
        let known = |n: &Node| supported(n.base()) || self.painters.contains_key(n.base());
        let missing = self.tree.nodes.iter().filter(|n| !known(n));
        missing.map(|n| n.base().to_owned()).collect()
    }

    /// How many objects the files have.
    pub fn len(&self) -> usize {
        self.tree.nodes.len()
    }

    /// Whether the files have no objects.
    pub fn is_empty(&self) -> bool {
        self.tree.nodes.is_empty()
    }

    /// A window filled with the object of this id or class, with any dialogs
    /// [`present`](Self::present)ed over it.
    pub fn window<A: UiApp>(&self, object: &str) -> Window<A> {
        let root = self.find(object);
        // A dialog can't be under itself.
        let dialogs: Vec<_> = self
            .open
            .iter()
            .copied()
            .filter(|n| Some(*n) != root)
            .collect();
        Window::custom(UiWidget {
            ui: self.clone(),
            node: root,
            dialogs,
        })
    }

    /// The object of this id or class, for use among other widgets.
    pub fn widget<A: UiApp>(&self, object: &str) -> impl Widget<A> + 'static {
        UiWidget {
            ui: self.clone(),
            node: self.find(object),
            dialogs: Vec::new(),
        }
    }

    fn set_node(&mut self, node: NodeId, property: &str, value: Value) {
        // A two-way binding is changed at its source.
        let mut at = (node, property.to_owned());
        let mut value = value;
        for _ in 0..8 {
            if self.changed.contains_key(&at) {
                break;
            }
            let Some((Value::Bind(e), scope)) = self.tree.nodes[at.0].props.get(&at.1) else {
                break;
            };
            let Expression::Property {
                object,
                path,
                inverted,
                bidirectional: true,
            } = e
            else {
                break;
            };
            let (Some(source), [property]) = (self.tree.lookup(object, *scope), path.as_slice())
            else {
                break;
            };
            if *inverted && let Value::Bool(b) = &mut value {
                *b = !*b;
            }
            at = (source, property.clone());
        }
        Rc::make_mut(&mut self.changed).insert(at, value);
    }

    fn value(
        &self,
        node: NodeId,
        property: &str,
        setters: &Properties,
        depth: usize,
    ) -> Option<Value> {
        let key = (node, property.to_owned());
        if let Some(v) = setters.get(&key).or_else(|| self.changed.get(&key)) {
            return Some(v.clone());
        }
        let Some(value) = self.tree.nodes[node].props.get(property) else {
            // A control's number is that of its adjustment until it changes.
            let adjustment = (property == "value").then(|| self.object_in(node, "adjustment"));
            let adjustment = adjustment.flatten().filter(|a| *a != node && depth < 16)?;
            return self.value(adjustment, property, setters, depth + 1);
        };
        match value {
            (Value::Bind(e), scope) => self.evaluate(e, *scope, setters, depth),
            (v, _) => Some(v.clone()),
        }
    }

    fn evaluate(
        &self,
        e: &Expression,
        scope: usize,
        setters: &Properties,
        depth: usize,
    ) -> Option<Value> {
        // Bindings may form a loop.
        if depth > 16 {
            return None;
        }
        match e {
            Expression::Literal(v) => Some((**v).clone()),
            Expression::Closure { name, arguments } => {
                let f = self.closures.get(name)?;
                let arguments: Vec<_> = arguments
                    .iter()
                    .map(|a| {
                        self.evaluate(a, scope, setters, depth + 1)
                            .unwrap_or(Value::Null)
                    })
                    .collect();
                Some(f(&arguments))
            }
            Expression::Property {
                object,
                path,
                inverted,
                ..
            } => {
                let mut node = self.tree.lookup(object, scope)?;
                let (last, before) = path.split_last()?;
                for step in before {
                    node = self.object_in(node, step)?;
                }
                let value = self.value(node, last, setters, depth + 1);
                let value = value.or_else(|| default(self.tree.nodes[node].base(), last));
                match value {
                    Some(Value::Bool(b)) => Some(Value::Bool(b != *inverted)),
                    v => v,
                }
            }
        }
    }

    /// The object a property holds or names.
    fn object_in(&self, node: NodeId, property: &str) -> Option<NodeId> {
        let n = &self.tree.nodes[node];
        if let Some(Value::Ident(id)) = self.changed.get(&(node, property.to_owned())) {
            // Put there by `set_object`.
            if let Some(id) = id.strip_prefix('#') {
                return id.parse().ok();
            }
            return self.tree.lookup(id, n.scope);
        }
        n.slots
            .get(property)
            .copied()
            .or_else(|| match n.props.get(property)? {
                (Value::Ident(id), scope) => self.tree.lookup(id, *scope),
                _ => None,
            })
    }
}

impl Node {
    fn base(&self) -> &str {
        self.classes.last().map_or("", String::as_str)
    }
}

impl Tree {
    fn lookup(&self, id: &str, scope: usize) -> Option<NodeId> {
        self.scopes[scope].get(id).copied()
    }
}

/// Values GTK has before anyone sets them, where bindings need them.
fn default(class: &str, property: &str) -> Option<Value> {
    Some(match (class, property) {
        (_, "visible" | "sensitive") => Value::Bool(true),
        (_, "title" | "label" | "text" | "subtitle") => Value::String(String::new()),
        ("GtkStack" | "AdwViewStack", "visible-child-name") => return None,
        _ => Value::Bool(false),
    })
}

struct TreeBuilder {
    tree: Tree,
    templates: Templates,
    /// Templates being expanded, so one inside itself ends.
    within: Vec<String>,
}

impl TreeBuilder {
    fn scope(&mut self, ids: HashMap<String, NodeId>) -> usize {
        self.tree.scopes.push(ids);
        self.tree.scopes.len() - 1
    }

    fn object(&mut self, o: &Object, scope: usize, parent: Option<NodeId>) -> NodeId {
        let node = self.tree.nodes.len();
        let key = match &o.id {
            Some(id) if self.tree.keys.insert(id.clone()) => id.clone(),
            _ => format!("node-{node}"),
        };
        self.tree.nodes.push(Node {
            id: o.id.clone(),
            key,
            scope,
            parent,
            ..Node::default()
        });
        if let Some(id) = &o.id {
            self.tree.scopes[scope].insert(id.clone(), node);
        }
        self.class(
            node,
            &o.class,
            o.template_parent.is_some().then_some(o),
            scope,
        );
        if o.template_parent.is_none() {
            self.fill(node, o, scope);
        }
        node
    }

    /// Adds what the class's template has. The object's own properties go over it.
    fn class(&mut self, node: NodeId, class: &str, own: Option<&Object>, outer: usize) {
        self.tree.nodes[node].classes.push(class.to_owned());
        let found = own
            .map(|o| Rc::new(o.clone()))
            .or_else(|| self.templates.get(class).cloned());
        let Some(template) = found else { return };
        if self.within.iter().any(|w| w == class) {
            return;
        }
        self.within.push(class.to_owned());
        let mut ids = if own.is_some() {
            self.tree.scopes[outer].clone()
        } else {
            HashMap::new()
        };
        ids.insert("template".into(), node);
        ids.insert(class.to_owned(), node);
        let scope = self.scope(ids);
        if let Some(parent) = &template.template_parent {
            self.class(node, parent, None, scope);
        }
        self.fill(node, &template, scope);
        self.within.pop();
    }

    fn fill(&mut self, node: NodeId, o: &Object, scope: usize) {
        for (name, value) in &o.properties {
            if let Value::Object(inner) = value {
                let inner = self.object(inner, scope, Some(node));
                self.tree.nodes[node].slots.insert(name.clone(), inner);
            } else {
                let n = &mut self.tree.nodes[node];
                n.slots.remove(name);
                n.props.insert(name.clone(), (value.clone(), scope));
            }
        }
        for (_, label) in o.accessibility.iter().filter(|(name, _)| name == "label") {
            let props = &mut self.tree.nodes[node].props;
            props.insert(ACCESSIBLE_LABEL.into(), (label.clone(), scope));
        }
        for c in &o.children {
            let child = self.object(&c.object, scope, Some(node));
            self.tree.nodes[node].children.push((c.kind.clone(), child));
        }
        let n = &mut self.tree.nodes[node];
        n.signals.extend(o.signals.iter().cloned());
        n.styles.extend(o.styles.iter().cloned());
        n.items.extend(o.items.iter().cloned());
        n.marks.extend(o.marks.iter().cloned());
        n.layout.extend(o.layout.iter().cloned());
        if o.condition.is_some() {
            n.condition.clone_from(&o.condition);
            n.setters.clone_from(&o.setters);
            n.scope = scope;
        }
    }
}

/// A value as text. Markup and mnemonics are left in.
fn plain(v: &Value) -> String {
    match v {
        Value::String(s) | Value::Ident(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => Some(*n),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

/// Drops Pango markup, for text whose styling isn't shown.
fn strip_markup(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(at) = rest.find('<') {
        let Some(len) = rest[at..].find('>') else {
            break;
        };
        out.push_str(&rest[..at]);
        rest = &rest[at + len + 1..];
    }
    out.push_str(rest);
    let entities = [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
        ("&#39;", "'"),
        ("&amp;", "&"),
    ];
    entities
        .iter()
        .fold(out, |s, (from, to)| s.replace(from, to))
}

/// Drops the underscore that marks a mnemonic; two make a real one.
fn strip_mnemonic(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '_' {
            out.push(c);
        } else if chars.peek() == Some(&'_') {
            out.push('_');
            chars.next();
        }
    }
    out
}

/// Whether an `AdwBreakpoint` condition holds in a window this big.
fn matches(condition: &str, width: f32, height: f32, text_scale: f32) -> bool {
    // `or` binds looser than `and`; parentheses only group in the few files that have them.
    let clean = condition.replace(['(', ')'], " ");
    clean.split(" or ").any(|all| {
        all.split(" and ").all(|part| {
            let Some((what, amount)) = part.split_once(':') else {
                return false;
            };
            let (what, amount) = (what.trim(), amount.trim());
            let digits = amount.trim_end_matches(char::is_alphabetic);
            let Ok(mut n) = digits.trim().parse::<f32>() else {
                let Some((w, h)) = amount.split_once('/') else {
                    return false;
                };
                let (Ok(w), Ok(h)) = (w.trim().parse::<f32>(), h.trim().parse::<f32>()) else {
                    return false;
                };
                return match what {
                    "min-aspect-ratio" => width * h >= height * w,
                    "max-aspect-ratio" => width * h <= height * w,
                    _ => false,
                };
            };
            n *= match &amount[digits.len()..] {
                "sp" => text_scale,
                "pt" => 96.0 / 72.0 * text_scale,
                _ => 1.0,
            };
            match what {
                "min-width" => width >= n,
                "max-width" => width <= n,
                "min-height" => height >= n,
                "max-height" => height <= n,
                "min-aspect-ratio" => width >= height * n,
                "max-aspect-ratio" => width <= height * n,
                _ => false,
            }
        })
    })
}

/// Everything [`Painting::draw`] and the containers around it understand.
const SUPPORTED: &[&str] = &[
    "AdwActionRow",
    "AdwAlertDialog",
    "AdwApplicationWindow",
    "AdwAvatar",
    "AdwBanner",
    "AdwBin",
    "AdwBottomSheet",
    "AdwBreakpoint",
    "AdwBreakpointBin",
    "AdwButtonContent",
    "AdwButtonRow",
    "AdwCarousel",
    "AdwCarouselIndicatorDots",
    "AdwCarouselIndicatorLines",
    "AdwClamp",
    "AdwClampScrollable",
    "AdwComboRow",
    "AdwDialog",
    "AdwEntryRow",
    "AdwExpanderRow",
    "AdwHeaderBar",
    "AdwInlineViewSwitcher",
    "AdwLayout",
    "AdwLayoutSlot",
    "AdwMultiLayoutView",
    "AdwNavigationPage",
    "AdwNavigationSplitView",
    "AdwNavigationView",
    "AdwOverlaySplitView",
    "AdwPasswordEntryRow",
    "AdwPreferencesDialog",
    "AdwPreferencesGroup",
    "AdwPreferencesPage",
    "AdwPreferencesRow",
    "AdwPreferencesWindow",
    "AdwShortcutLabel",
    "AdwShortcutsDialog",
    "AdwShortcutsItem",
    "AdwShortcutsSection",
    "AdwSidebar",
    "AdwSidebarItem",
    "AdwSidebarSection",
    "AdwSpinRow",
    "AdwSpinner",
    "AdwSplitButton",
    "AdwStatusPage",
    "AdwSwitchRow",
    "AdwTabBar",
    "AdwTabPage",
    "AdwTabView",
    "AdwToastOverlay",
    "AdwToggle",
    "AdwToggleGroup",
    "AdwToolbarView",
    "AdwViewStack",
    "AdwViewStackPage",
    "AdwViewSwitcher",
    "AdwViewSwitcherBar",
    "AdwWindow",
    "AdwWindowTitle",
    "AdwWrapBox",
    "GMenu",
    "GtkActionBar",
    "GtkAdjustment",
    "GtkApplicationWindow",
    "GtkAspectFrame",
    "GtkBox",
    "GtkButton",
    "GtkCenterBox",
    "GtkCheckButton",
    "GtkComboBox",
    "GtkComboBoxText",
    "GtkDialog",
    "GtkDropDown",
    "GtkEditableLabel",
    "GtkEntry",
    "GtkExpander",
    "GtkFixed",
    "GtkFlowBox",
    "GtkFlowBoxChild",
    "GtkFrame",
    "GtkGrid",
    "GtkHeaderBar",
    "GtkImage",
    "GtkInscription",
    "GtkLabel",
    "GtkLevelBar",
    "GtkLinkButton",
    "GtkListBox",
    "GtkListBoxRow",
    "GtkMenuButton",
    "GtkOverlay",
    "GtkPaned",
    "GtkPasswordEntry",
    "GtkPicture",
    "GtkPopover",
    "GtkPopoverMenu",
    "GtkProgressBar",
    "GtkRevealer",
    "GtkScale",
    "GtkScrolledWindow",
    "GtkSearchBar",
    "GtkSearchEntry",
    "GtkSeparator",
    "GtkShortcutLabel",
    "GtkSpinButton",
    "GtkSpinner",
    "GtkStack",
    "GtkStackPage",
    "GtkStackSwitcher",
    "GtkStringList",
    "GtkStringObject",
    "GtkSwitch",
    "GtkText",
    "GtkTextView",
    "GtkToggleButton",
    "GtkViewport",
    "GtkWidget",
    "GtkWindow",
    "GtkWindowHandle",
    "item",
    "section",
    "submenu",
];

/// Objects that aren't widgets and have nothing to show. Rune does what they were for.
const INVISIBLE: &[&str] = &[
    "GtkEntryBuffer",
    "GtkEventControllerFocus",
    "GtkEventControllerKey",
    "GtkEventControllerMotion",
    "GtkEventControllerScroll",
    "GtkGestureClick",
    "GtkGestureDrag",
    "GtkGestureLongPress",
    "GtkGestureSwipe",
    "GtkListStore",
    "GtkShortcut",
    "GtkShortcutController",
    "GtkSizeGroup",
    "GtkTextBuffer",
];

fn supported(class: &str) -> bool {
    SUPPORTED.contains(&class) || INVISIBLE.contains(&class)
}

struct UiWidget {
    ui: Ui,
    node: Option<NodeId>,
    dialogs: Vec<NodeId>,
}

impl<A: UiApp> Widget<A> for UiWidget {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let Some(node) = self.node else { return el() };
        let mut setters = HashMap::new();
        for n in &self.ui.tree.nodes {
            let Some(condition) = &n.condition else {
                continue;
            };
            if matches(condition, b.width, b.height, b.style.prefs.text_scale) {
                for (object, property, value) in &n.setters {
                    if let Some(target) = self.ui.tree.lookup(object, n.scope) {
                        setters.insert((target, property.clone()), value.clone());
                    }
                }
            }
        }
        let paint = Painting(Rc::new(Frame {
            ui: self.ui,
            setters,
        }));
        let content = paint.fill(node, b);
        for dialog in self.dialogs {
            paint.dialog(dialog, b);
        }
        content
    }
}

struct Frame {
    ui: Ui,
    /// Properties the breakpoints in effect set.
    setters: Properties,
}

/// Draws one frame. Cloned into widgets that draw their children later.
#[derive(Clone)]
struct Painting(Rc<Frame>);

/// The direction the parent puts its children in.
#[derive(Clone, Copy, PartialEq)]
enum Flow {
    Across,
    Down,
}

impl Painting {
    fn node(&self, n: NodeId) -> &Node {
        &self.0.ui.tree.nodes[n]
    }

    fn get(&self, n: NodeId, property: &str) -> Option<Value> {
        self.0.ui.value(n, property, &self.0.setters, 0)
    }

    fn flag(&self, n: NodeId, property: &str, default: bool) -> bool {
        match self.get(n, property) {
            Some(Value::Bool(b)) => b,
            // XML files write booleans as 0 and 1 too.
            Some(Value::Number(n)) if n == 0.0 || n == 1.0 => n == 1.0,
            _ => default,
        }
    }

    fn num(&self, n: NodeId, property: &str, default: f64) -> f64 {
        self.get(n, property)
            .and_then(|v| number(&v))
            .unwrap_or(default)
    }

    fn string(&self, n: NodeId, property: &str) -> String {
        if !self.0.setters.contains_key(&(n, property.to_owned()))
            && let Some(text) = self.0.ui.translation(n, property)
        {
            return text;
        }
        self.get(n, property).map(|v| plain(&v)).unwrap_or_default()
    }

    /// Text to show, without markup or mnemonics.
    fn text(&self, n: NodeId, property: &str) -> String {
        let mut s = self.string(n, property);
        let class = self.node(n).base();
        let markup =
            class.starts_with("Adw") || class == "GtkLabel" && self.flag(n, "use-markup", false);
        if self.flag(n, "use-underline", false)
            || matches!(class, "item" | "submenu" | "GtkLinkButton")
        {
            s = strip_mnemonic(&s);
        }
        if markup { strip_markup(&s) } else { s }
    }

    fn slot(&self, n: NodeId, property: &str) -> Option<NodeId> {
        if let Some(v) = self.0.setters.get(&(n, property.to_owned())) {
            return match v {
                Value::Ident(id) => self.0.ui.tree.lookup(id, self.node(n).scope),
                _ => None,
            };
        }
        self.0.ui.object_in(n, property)
    }

    fn visible(&self, n: NodeId) -> bool {
        let class = self.node(n).base();
        self.flag(n, "visible", true)
            && !INVISIBLE.contains(&class)
            && !matches!(
                class,
                "AdwBreakpoint" | "GtkAdjustment" | "GtkStringList" | "GMenu"
            )
    }

    fn enabled(&self, n: NodeId) -> bool {
        let mut at = Some(n);
        while let Some(n) = at {
            if !self.flag(n, "sensitive", true) {
                return false;
            }
            at = self.node(n).parent;
        }
        true
    }

    fn has_style(&self, n: NodeId, class: &str) -> bool {
        self.node(n).styles.iter().any(|s| s == class)
    }

    fn key(&self, n: NodeId) -> String {
        self.node(n).key.clone()
    }

    /// The visible children of one type, or of none in particular.
    fn children(&self, n: NodeId, kind: Option<&str>) -> Vec<NodeId> {
        let children = self.node(n).children.iter();
        let of_kind = children.filter(|(k, _)| k.as_deref() == kind);
        of_kind
            .map(|(_, c)| *c)
            .filter(|c| self.visible(*c))
            .collect()
    }

    /// The one thing inside a widget that holds one.
    fn inner(&self, n: NodeId) -> Option<NodeId> {
        let slot = self.slot(n, "child").or_else(|| self.slot(n, "content"));
        slot.filter(|c| self.visible(*c)).or_else(|| {
            let mut children = self.node(n).children.iter().map(|(_, c)| *c);
            children.find(|c| self.visible(*c))
        })
    }

    /// `hexpand` or `vexpand`, which GTK passes up from children.
    fn expands(&self, n: NodeId, property: &str) -> bool {
        match self.get(n, property) {
            Some(Value::Bool(b)) => return b,
            Some(_) => return false,
            None => {}
        }
        let node = self.node(n);
        let down = property == "vexpand";
        match node.base() {
            "AdwPreferencesPage" | "AdwStatusPage" | "AdwToolbarView" | "AdwNavigationView" => {
                return true;
            }
            "GtkButton" | "GtkMenuButton" | "GtkPopover" => return false,
            "GtkEntry" | "GtkSearchEntry" | "GtkScale" if !down => return false,
            _ => {}
        }
        let slots = ["child", "content", "center-widget"];
        let slots = slots.iter().filter_map(|s| node.slots.get(*s));
        let mut inner = node.children.iter().map(|(_, c)| c).chain(slots);
        inner.any(|c| self.visible(*c) && self.expands(*c, property))
    }

    /// Tells the app about a signal.
    fn emit<A: UiApp>(
        &self,
        app: &mut A,
        ev: &mut Event<'_>,
        n: NodeId,
        name: &str,
        detail: Option<&str>,
    ) {
        let node = self.node(n);
        let object = node.id.clone().unwrap_or_else(|| node.classes[0].clone());
        for s in node.signals.iter().filter(|s| s.name == name) {
            let signal = Signal {
                handler: s.handler.clone(),
                object: object.clone(),
                name: name.into(),
                detail: detail.map(Into::into),
            };
            app.signal(&signal, ev);
        }
    }

    fn pressed<A: UiApp>(
        &self,
        app: &mut A,
        ev: &mut Event<'_>,
        n: NodeId,
        class: &str,
        (x, y): (f32, f32),
        (width, height): (f32, f32),
    ) {
        let ui = app.ui();
        ui.set_node(n, "pressed-x", Value::Number(f64::from(x)));
        ui.set_node(n, "pressed-y", Value::Number(f64::from(y)));
        ui.set_node(n, "width", Value::Number(f64::from(width)));
        ui.set_node(n, "height", Value::Number(f64::from(height)));
        let node = self.node(n);
        let signal = Signal {
            handler: class.into(),
            object: node.id.clone().unwrap_or_else(|| node.classes[0].clone()),
            name: "pressed".into(),
            detail: None,
        };
        app.signal(&signal, ev);
    }

    /// Changes a property for the user, and tells the app.
    fn change<A: UiApp>(
        &self,
        app: &mut A,
        ev: &mut Event<'_>,
        n: NodeId,
        property: &str,
        value: impl Into<Value>,
    ) {
        app.ui().set_node(n, property, value.into());
        self.emit(app, ev, n, &format!("notify::{property}"), None);
    }

    /// Does what pressing a widget does.
    fn activate<A: UiApp>(&self, app: &mut A, ev: &mut Event<'_>, n: NodeId) {
        match self.node(n).base() {
            "GtkSwitch" | "AdwSwitchRow" => {
                let on = !self.flag(n, "active", false);
                self.change(app, ev, n, "active", on);
                self.emit(app, ev, n, "state-set", None);
            }
            "GtkToggleButton" => {
                self.toggle_exclusively(app, ev, n);
                self.emit(app, ev, n, "clicked", None);
            }
            "GtkCheckButton" => self.toggle_exclusively(app, ev, n),
            _ => {
                self.emit(app, ev, n, "clicked", None);
                self.emit(app, ev, n, "activated", None);
                self.emit(app, ev, n, "activate", None);
                self.action(app, ev, n);
            }
        }
    }

    /// Toggles a button, and turns the rest of its `group` off.
    fn toggle_exclusively<A: UiApp>(&self, app: &mut A, ev: &mut Event<'_>, n: NodeId) {
        let on = !self.flag(n, "active", false);
        let group = self.group(n);
        if group.len() > 1 {
            // The one that is on stays on until another takes over.
            if !on {
                return;
            }
            for other in group
                .into_iter()
                .filter(|o| *o != n && self.flag(*o, "active", false))
            {
                self.change(app, ev, other, "active", false);
                self.emit(app, ev, other, "toggled", None);
            }
        }
        self.change(app, ev, n, "active", on);
        self.emit(app, ev, n, "toggled", None);
    }

    /// The buttons of the same `group`, this one included.
    fn group(&self, n: NodeId) -> Vec<NodeId> {
        let head = |n| self.slot(n, "group").unwrap_or(n);
        let all = 0..self.0.ui.tree.nodes.len();
        all.filter(|o| self.node(*o).base() == self.node(n).base() && head(*o) == head(n))
            .collect()
    }

    /// Runs a widget's `action-name`: navigation here, anything else in the app.
    fn action<A: UiApp>(&self, app: &mut A, ev: &mut Event<'_>, n: NodeId) {
        let action = self.string(n, "action-name");
        let action = if action.is_empty() {
            self.string(n, "action")
        } else {
            action
        };
        if action.is_empty() {
            return;
        }
        let target = self.string(n, "action-target");
        let target = target.trim_matches(['\'', '"']).to_owned();
        match action.as_str() {
            "navigation.push" => {
                let page = (0..self.0.ui.tree.nodes.len()).find(|p| {
                    self.node(*p).base() == "AdwNavigationPage" && self.string(*p, "tag") == target
                });
                let Some(page) = page else { return };
                let Some(view) = self.node(page).parent else {
                    return;
                };
                if self.node(view).base() == "AdwNavigationSplitView" {
                    self.change(app, ev, view, "show-content", true);
                    return;
                }
                let mut stack = self.pushed(view);
                stack.push(page);
                self.set_pushed(app, view, &stack);
                self.emit(app, ev, view, "pushed", None);
            }
            "navigation.pop" => {
                let mut at = self.node(n).parent;
                while let Some(view) = at {
                    if self.node(view).base() == "AdwNavigationView" {
                        self.pop(app, ev, view);
                        return;
                    }
                    at = self.node(view).parent;
                }
            }
            "window.close" => match app.ui().open.pop() {
                Some(_) => {}
                None => ev.close(),
            },
            _ => {
                let object = self.node(n).id.clone().unwrap_or_default();
                let detail = Some(target).filter(|t| !t.is_empty());
                app.signal(
                    &Signal {
                        handler: action,
                        object,
                        name: "action".into(),
                        detail,
                    },
                    ev,
                );
            }
        }
    }

    /// The pages of a navigation view, bottom to top.
    fn pushed(&self, view: NodeId) -> Vec<NodeId> {
        if let Some(Value::List(l)) = self.get(view, "navigation-stack") {
            return l.iter().filter_map(number).map(|n| n as NodeId).collect();
        }
        self.children(view, None).into_iter().take(1).collect()
    }

    fn set_pushed<A: UiApp>(&self, app: &mut A, view: NodeId, stack: &[NodeId]) {
        let stack = stack.iter().map(|n| Value::Number(*n as f64)).collect();
        app.ui()
            .set_node(view, "navigation-stack", Value::List(stack));
    }

    fn pop<A: UiApp>(&self, app: &mut A, ev: &mut Event<'_>, view: NodeId) {
        let mut stack = self.pushed(view);
        if stack.len() > 1 {
            stack.pop();
            self.set_pushed(app, view, &stack);
            self.emit(app, ev, view, "popped", None);
        }
    }

    /// A widget that fills the space it is given.
    fn fill<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let e = self.draw(n, b);
        let e = self.margins(n, e).w_full();
        let around = col().w_full().grow(1.0).shrink().min_h(0.0);
        match self.string(n, "valign").as_str() {
            "center" => around.justify_center().child(e.shrink()),
            "end" => around.justify_end().child(e.shrink()),
            _ => e.grow(1.0).shrink().min_h(0.0),
        }
    }

    fn margins(&self, n: NodeId, e: El) -> El {
        let side = |name: &str| self.num(n, name, 0.0) as f32;
        let (l, r) = (side("margin-start"), side("margin-end"));
        let (t, bottom) = (side("margin-top"), side("margin-bottom"));
        if l + r + t + bottom == 0.0 {
            return e;
        }
        // Padding on a box around it, so that `w_full` counts the margins.
        let e = e.w_full().grow(1.0).shrink().min_h(0.0);
        col().pl(l).pr(r).pt(t).pb(bottom).child(e)
    }

    /// A widget with its size, alignment and expansion, as a child of a box.
    fn child<A: UiApp>(&self, n: NodeId, flow: Flow, b: &mut Build<'_, A>) -> El {
        let class = self.node(n).base();
        let mut e = self.draw(n, b);
        let (w, h) = (
            self.num(n, "width-request", -1.0),
            self.num(n, "height-request", -1.0),
        );
        if w > 0.0 {
            e = e.min_w(w as f32);
        }
        if h > 0.0 {
            e = e.min_h(h as f32);
        }
        let sensitive = self.flag(n, "sensitive", true);
        // Controls fade by themselves; plain text and pictures don't.
        if !sensitive && matches!(class, "GtkLabel" | "GtkImage" | "GtkPicture") {
            e = e.opacity(0.5);
        }
        let opacity = self.num(n, "opacity", 1.0) as f32;
        if opacity < 1.0 {
            e = e.opacity(opacity);
        }
        let tip = self.string(n, "tooltip-text");
        if !tip.is_empty() && !matches!(class, "GtkButton" | "GtkMenuButton") {
            e = e.help(tip);
        }
        let e = self.margins(n, e);
        let (h_align, v_align) = (self.string(n, "halign"), self.string(n, "valign"));
        let (wide, tall) = (self.expands(n, "hexpand"), self.expands(n, "vexpand"));
        let (cross, main) = match flow {
            Flow::Down => (h_align.as_str(), v_align.as_str()),
            Flow::Across => (v_align.as_str(), h_align.as_str()),
        };
        let grows = if flow == Flow::Down { tall } else { wide };
        let e = match cross {
            "start" => e.self_start(),
            "end" => e.self_end(),
            "center" | "baseline" | "baseline-center" => e.self_center(),
            // These have a size of their own, and sit in the middle of what they get.
            _ if matches!(
                class,
                "AdwAvatar" | "AdwSpinner" | "GtkSpinner" | "GtkImage" | "GtkSwitch"
            ) =>
            {
                e.self_center()
            }
            _ => e.self_stretch(),
        };
        if !grows {
            return e.shrink();
        }
        if main.is_empty() || main == "fill" {
            let e = e.grow(1.0).shrink();
            return if flow == Flow::Down {
                let least = self.num(n, "min-content-height", 0.0).max(h);
                e.min_h(least.max(0.0) as f32)
            } else {
                e.min_w(0.0).w(0.0)
            };
        }
        // Expanding without filling: the room goes around it.
        let around = if flow == Flow::Down { col() } else { row() };
        let around = around.grow(1.0).shrink().self_stretch();
        match main {
            "start" => around,
            "end" => around.justify_end(),
            _ => around.justify_center(),
        }
        .child(e)
    }

    fn draw<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        for class in &self.node(n).classes {
            if let Some(paint) = self.0.ui.painters.get(class) {
                let painted = Painted {
                    style: b.style,
                    painting: self,
                    node: n,
                };
                let paint_frame = self.clone();
                let class = class.clone();
                return paint(&painted).key(self.key(n)).on_any_press(
                    move |shell: &mut Shell<A>,
                          button,
                          at: rune::PointerEvent,
                          tx: &mut rune::Tx| {
                        let inside = (0.0..=at.w).contains(&at.x) && (0.0..=at.h).contains(&at.y);
                        if button == rune::PointerButton::Primary && inside {
                            let (x, y, size) = (at.x, at.y, (at.w, at.h));
                            shell.event(tx, |app, ev| {
                                paint_frame.pressed(app, ev, n, &class, (x, y), size)
                            });
                        }
                    },
                );
            }
        }
        let e = self.draw_class(n, b);
        let s = &b.style;
        let own = self.node(n).styles.iter();
        let own = own.filter_map(|class| self.0.ui.css.get(class));
        let e = own.fold(e, |e, style| style(s, e));
        let class = self.node(n).base();
        if self.has_style(n, "card") && !matches!(class, "GtkButton" | "GtkListBox") {
            return s.card(e);
        }
        if self.has_style(n, "toolbar") {
            return e.px(6.0).py(6.0);
        }
        e
    }

    fn draw_class<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let class = self.node(n).base().to_owned();
        match class.as_str() {
            "GtkBox" | "AdwWrapBox" | "GtkFlowBox" => self.line(n, &class, b),
            "GtkCenterBox" => self.center_box(n, b),
            "GtkGrid" => self.grid(n, b),
            "GtkPaned" => {
                let ends = [self.slot(n, "start-child"), self.slot(n, "end-child")];
                let ends = ends.into_iter().flatten().filter(|c| self.visible(*c));
                let across = self.string(n, "orientation") != "vertical";
                let base = if across { row() } else { col() };
                ends.fold(base.items_stretch(), |e, c| e.child(self.fill(c, b).w(0.0)))
            }
            "GtkOverlay" => {
                let mut e = el();
                if let Some(c) = self
                    .slot(n, "child")
                    .or_else(|| self.children(n, None).first().copied())
                {
                    e = e.child(self.fill(c, b));
                }
                for c in self.children(n, Some("overlay")) {
                    if self.node(c).base() == "AdwBin" && self.inner(c).is_none() {
                        continue;
                    }
                    // One in a corner keeps its own size.
                    let edge = |property: &str| match self.string(c, property).as_str() {
                        "start" => Some((Some(0.0), None)),
                        "end" => Some((None, Some(0.0))),
                        _ => None,
                    };
                    if let (Some((left, right)), Some((top, bottom))) =
                        (edge("halign"), edge("valign"))
                    {
                        let corner = self.draw(c, b);
                        e = e.child(self.margins(c, corner).pin(left, top, right, bottom));
                        continue;
                    }
                    let layer = col().absolute(0.0, 0.0).w_full().h_full();
                    let layer = match self.string(c, "valign").as_str() {
                        "start" => layer,
                        "end" => layer.justify_end(),
                        _ => layer.justify_center(),
                    };
                    e = e.child(layer.child(self.child(c, Flow::Down, b)));
                }
                e
            }
            "GtkLabel" | "GtkInscription" => self.label(n, &s),
            "GtkEditableLabel" => text(self.string(n, "text")).font(s.body()),
            "GtkImage" | "GtkPicture" => {
                let size = self.num(n, "pixel-size", -1.0) as f32;
                let large = self.string(n, "icon-size") == "large";
                let size = if size > 0.0 {
                    size
                } else if large {
                    32.0
                } else {
                    16.0
                };
                // A resource is the icon that the app added under the name of the file.
                let file = self.string(n, "file");
                let name = match file.strip_prefix("resource://") {
                    Some(path) => {
                        let stem = std::path::Path::new(path).file_stem();
                        stem.unwrap_or_default().to_string_lossy().into_owned()
                    }
                    None => self.string(n, "icon-name"),
                };
                let asked =
                    self.num(n, "width-request", -1.0)
                        .max(self.num(n, "height-request", -1.0)) as f32;
                let size = if asked > 0.0 && class == "GtkPicture" {
                    asked
                } else {
                    size
                };
                let from_file = std::path::Path::new(&file);
                if let Some(picture) = crate::widgets::file_picture(from_file, size) {
                    picture
                } else if let Some(picture) = (class == "GtkPicture" && asked <= 0.0)
                    .then(|| crate::icon::natural_picture(&name, b.pane))
                    .flatten()
                {
                    picture
                } else if class == "GtkPicture" {
                    crate::icon::wide(&name, size, self.color(n, &s))
                } else {
                    crate::icon::any(&name, size, self.color(n, &s))
                }
            }
            "AdwSpinner" | "GtkSpinner" => {
                let asked =
                    self.num(n, "width-request", 16.0)
                        .max(self.num(n, "height-request", 16.0));
                if class == "GtkSpinner" && !self.flag(n, "spinning", false) {
                    return el().size(16.0, 16.0);
                }
                Widget::<A>::build(Box::new(Spinner::new(asked as f32)), b)
            }
            "GtkSeparator" => {
                let e = el().fill(s.border());
                if self.has_style(n, "spacer") {
                    return el().size(12.0, 12.0);
                }
                if self.string(n, "orientation") == "vertical" {
                    e.w(1.0)
                } else {
                    e.h(1.0)
                }
            }
            "GtkProgressBar" => {
                let bar = Box::new(ProgressBar::new(self.num(n, "fraction", 0.0)));
                Widget::<A>::build(bar, b).label(self.name(n))
            }
            "GtkLevelBar" => {
                let (low, high) = (self.num(n, "min-value", 0.0), self.num(n, "max-value", 1.0));
                let at = (self.num(n, "value", 0.0) - low) / (high - low);
                Widget::<A>::build(Box::new(ProgressBar::new(at)), b)
            }
            "AdwAvatar" => {
                let name = if self.flag(n, "show-initials", false) {
                    self.string(n, "text")
                } else {
                    String::new()
                };
                let avatar = Avatar::new(self.num(n, "size", 48.0) as f32, name);
                // A `GdkTexture` in GTK; the file of one here.
                let avatar = match self.string(n, "custom-image") {
                    file if file.is_empty() => avatar,
                    file => avatar.image(file),
                };
                Widget::<A>::build(Box::new(avatar), b).key(self.key(n))
            }
            "AdwShortcutLabel" | "GtkShortcutLabel" => {
                ShortcutLabel::new(self.string(n, "accelerator")).draw(&s)
            }
            "AdwWindowTitle" => {
                window_title(&s, self.text(n, "title"), Some(self.text(n, "subtitle")))
            }
            "GtkButton" | "GtkToggleButton" | "GtkLinkButton" => self.button(n, b),
            "GtkMenuButton" => self.menu_button(n, b),
            "AdwSplitButton" => {
                let (button, menu) = (self.button(n, b), self.menu_button(n, b));
                crate::widgets::split(&s, button, menu, self.has_style(n, "flat"))
            }
            "GtkSwitch" => {
                let paint = self.clone();
                let w = Switch::new(self.key(n), self.name(n), self.flag(n, "active", false));
                let w = w.enabled(self.enabled(n));
                Box::new(w.on_toggle(move |app: &mut A, _, ev| paint.activate(app, ev, n))).build(b)
            }
            "GtkCheckButton" => {
                let paint = self.clone();
                let active = self.flag(n, "active", false);
                let w = CheckButton::new(self.key(n), self.text(n, "label"), active);
                let w = if self.group(n).len() > 1 {
                    w.radio()
                } else {
                    w
                };
                let w = w.enabled(self.enabled(n));
                let e = Box::new(w.on_toggle(move |app: &mut A, _, ev| paint.activate(app, ev, n)))
                    .build(b);
                let e = if self.text(n, "label").is_empty() {
                    e.label(self.name(n))
                } else {
                    e
                };
                match self.slot(n, "child") {
                    Some(c) => e.child(self.child(c, Flow::Across, b)),
                    None => e,
                }
            }
            "GtkScale" => self.scale(n, b),
            "GtkSpinButton" => {
                let e = self.spin_row(n).build(b);
                e.min_h(34.0).px(0.0)
            }
            // One that can't be typed in is text to read, such as a log.
            "GtkTextView" if !self.flag(n, "editable", true) => {
                let side = |name: &str| self.num(n, name, 0.0) as f32;
                let mono = self.flag(n, "monospace", false);
                let style = if mono {
                    LabelStyle::Monospace
                } else {
                    LabelStyle::Body
                };
                let shown = text(self.string(n, "text")).font(s.label(style));
                let shown = shown.color(self.color(n, &s)).selectable(true);
                let shown = match self.string(n, "wrap-mode").as_str() {
                    "" | "none" => shown,
                    _ => shown.wrap(),
                };
                let shown = col().child(shown.self_stretch());
                let shown = shown.pl(side("left-margin")).pr(side("right-margin"));
                shown.pt(side("top-margin")).pb(side("bottom-margin"))
            }
            "GtkEntry" | "GtkText" | "GtkSearchEntry" | "GtkPasswordEntry" | "GtkTextView" => {
                self.entry(n, &class, b)
            }
            "GtkDropDown" | "GtkComboBoxText" => {
                let e = self.combo_row(n).build(b);
                e.min_h(34.0).px(9.0).radius(9.0).fill(s.tint(0.1))
            }
            "GtkComboBox" => self.combo_box(n, b),
            "GtkDialog" => self.old_dialog(n, b),
            "AdwToggleGroup" => self.toggle_group(n, b),
            "GtkStack" | "AdwViewStack" | "AdwTabView" => match self.stack_page(n) {
                Some(page) => {
                    let content = self.inner(page).unwrap_or(page);
                    if content == page
                        && self.node(page).base().ends_with("Page")
                        && self.node(page).base() != "AdwNavigationPage"
                        && self.node(page).base() != "AdwPreferencesPage"
                        && self.node(page).base() != "AdwStatusPage"
                    {
                        return el();
                    }
                    let whole = matches!(
                        self.node(page).base(),
                        "GtkStackPage" | "AdwViewStackPage" | "AdwTabPage" | "AdwLayout"
                    );
                    let shown = if whole { content } else { page };
                    match self.string(shown, "halign").as_str() {
                        "" | "fill" => col().child(self.fill(shown, b)),
                        _ => col().child(self.child(shown, Flow::Down, b)),
                    }
                }
                None => el(),
            },
            "AdwViewSwitcher"
            | "AdwViewSwitcherBar"
            | "AdwInlineViewSwitcher"
            | "GtkStackSwitcher" => self.switcher(n, &class, b),
            "AdwTabBar" => self.tab_bar(n, b),
            "AdwCarousel" => self.carousel(n, b),
            "AdwCarouselIndicatorDots" | "AdwCarouselIndicatorLines" => self.indicator(n, &s),
            "GtkListBox" => self.list_box(n, b),
            "AdwPreferencesGroup" => self.group_of_rows(n, b).build_keyed(self.key(n), b),
            "AdwPreferencesPage" => self.preferences_page(n, b),
            "AdwPreferencesDialog" | "AdwPreferencesWindow" => self.preferences_dialog(n, b),
            "AdwStatusPage" => {
                let mut page = StatusPage::new(self.string(n, "icon-name"), self.text(n, "title"));
                let description = self.text(n, "description");
                if !description.is_empty() {
                    page = page.description(description);
                }
                let mut page = page.build(b);
                if let Some(c) = self.inner(n) {
                    page = page.child(self.child(c, Flow::Down, b));
                }
                let scroll = col().key(format!("{}-scroll", self.key(n))).min_h(0.0);
                scroll
                    .scroll(rune::ScrollSpec::default())
                    .overscroll_behavior(rune::OverscrollBehavior::None)
                    .child(page)
            }
            "AdwBanner" => {
                if !self.flag(n, "revealed", false) {
                    return el();
                }
                let label = self.text(n, "button-label");
                let paint = self.clone();
                let button = (!label.is_empty()).then(|| {
                    Button::new(format!("{}-button", self.key(n)), label).on_press(
                        move |app: &mut A, ev| {
                            paint.emit(app, ev, n, "button-clicked", None);
                            paint.action(app, ev, n);
                        },
                    )
                });
                banner(b, self.text(n, "title"), button)
            }
            "AdwHeaderBar" | "GtkHeaderBar" => self.header_bar(n, b),
            "AdwToolbarView" => {
                let mut e = col();
                for c in self.children(n, Some("top")) {
                    e = e.child(self.child(c, Flow::Down, b));
                }
                if let Some(c) = self
                    .slot(n, "content")
                    .or_else(|| self.children(n, None).first().copied())
                {
                    e = e.child(self.fill(c, b));
                }
                for c in self.children(n, Some("bottom")) {
                    e = e.child(self.child(c, Flow::Down, b));
                }
                e
            }
            "GtkSearchBar" => {
                if !self.flag(n, "search-mode-enabled", false) {
                    return el();
                }
                let content = self.inner(n).map(|c| self.child(c, Flow::Down, b));
                content
                    .into_iter()
                    .fold(col().w_full().px(6.0).pb(6.0), El::child)
            }
            "GtkActionBar" => {
                let bar = row().w_full().min_h(46.0).px(6.0).items_center().gap(6.0);
                let side = |kind, b: &mut Build<'_, A>| {
                    let all = self.children(n, kind);
                    all.into_iter().fold(row().gap(6.0), |e, c| {
                        e.child(self.child(c, Flow::Across, b))
                    })
                };
                let (mut start, center, end) = (
                    side(Some("start"), b),
                    side(Some("center"), b),
                    side(Some("end"), b),
                );
                for c in self.children(n, None) {
                    start = start.child(self.child(c, Flow::Across, b));
                }
                let room = || el().grow(1.0);
                bar.child(start)
                    .child(room())
                    .child(center)
                    .child(room())
                    .child(end)
            }
            "GtkRevealer" if !self.flag(n, "reveal-child", false) => el(),
            "GtkExpander" => {
                let open = self.flag(n, "expanded", false);
                let paint = self.clone();
                let arrow = symbolic("pan-end-symbolic", 16.0, s.fg);
                let arrow = if open {
                    arrow.icon_rotation(std::f32::consts::FRAC_PI_2)
                } else {
                    arrow
                };
                let label = self.text(n, "label");
                let header = row()
                    .key(self.key(n))
                    .items_center()
                    .gap(6.0)
                    .role("button")
                    .expanded(open);
                let header = header.label(label.clone()).focusable(true);
                let header = header
                    .child(arrow)
                    .child(text(label).font(s.body()).a11y_hidden());
                let header = header.on_press(b.press(move |app: &mut A, ev| {
                    paint.change(app, ev, n, "expanded", !open);
                }));
                let e = col().gap(6.0).child(header);
                match self.inner(n).filter(|_| open) {
                    Some(c) => e.child(self.child(c, Flow::Down, b)),
                    None => e,
                }
            }
            "GtkScrolledWindow" => {
                let scroll = col().key(format!("{}-scroll", self.key(n))).min_h(0.0);
                let limit = self.num(n, "max-content-height", -1.0) as f32;
                let scroll = if limit > 0.0 {
                    scroll.max_h(limit)
                } else {
                    scroll
                };
                let least = self.num(n, "min-content-height", -1.0) as f32;
                let scroll = if least > 0.0 {
                    scroll.min_h(least)
                } else {
                    scroll
                };
                let scroll = scroll
                    .scroll(rune::ScrollSpec::default())
                    .overscroll_behavior(rune::OverscrollBehavior::None);
                match self.inner(n) {
                    // GTK scrolls these itself, and so do they here.
                    Some(c) if self.node(c).base() == "AdwPreferencesPage" => {
                        col().min_h(0.0).child(self.fill(c, b))
                    }
                    // In the middle for as long as it fits.
                    Some(c) if self.string(c, "valign") == "center" => scroll.child(
                        col()
                            .grow(1.0)
                            .justify_center()
                            .child(self.child(c, Flow::Down, b)),
                    ),
                    Some(c)
                        if self.node(c).base() == "AdwClamp"
                            && self
                                .inner(c)
                                .is_some_and(|c| self.string(c, "valign") == "center") =>
                    {
                        scroll.child(self.child(c, Flow::Down, b).grow(1.0))
                    }
                    Some(c) => scroll.child(self.child(c, Flow::Down, b)),
                    None => scroll,
                }
            }
            "AdwClamp" | "AdwClampScrollable" => {
                let limit = self.num(n, "maximum-size", 600.0) as f32;
                let width = if limit == 600.0 {
                    clamped(b.pane)
                } else {
                    limit.min(b.pane)
                };
                let e = col();
                match self.inner(n) {
                    Some(c) => {
                        let inner = col().w(width).shrink().self_center().grow(1.0);
                        e.child(inner.child(self.fill(c, b)))
                    }
                    None => e,
                }
            }
            "AdwMultiLayoutView" => {
                let layouts = self.children(n, None);
                let name = self.string(n, "layout-name");
                let named = layouts.iter().find(|l| self.string(**l, "name") == name);
                match named.or(layouts.first()).and_then(|l| self.inner(*l)) {
                    Some(c) => col().child(self.fill(c, b)),
                    None => el(),
                }
            }
            "AdwLayoutSlot" => {
                // The view's children of type `id` go wherever the layout puts the slot.
                let id = self.string(n, "id");
                let mut at = self.node(n).parent;
                while let Some(view) = at {
                    if self.node(view).base() == "AdwMultiLayoutView" {
                        if let Some(c) = self.children(view, Some(&id)).first() {
                            return self.child(*c, Flow::Down, b);
                        }
                        break;
                    }
                    at = self.node(view).parent;
                }
                el()
            }
            "AdwNavigationView" => self.navigation_view(n, b),
            "AdwNavigationSplitView" | "AdwOverlaySplitView" => self.split_view(n, b),
            "AdwShortcutsDialog" => self.shortcuts(n, b),
            "AdwButtonContent" => {
                let mut e = row().gap(6.0).center();
                e = e.child(symbolic(&self.string(n, "icon-name"), 16.0, s.fg));
                e.child(text(self.text(n, "label")).font(s.heading()))
            }
            c if c.ends_with("Row") && c.starts_with("Adw") || c == "GtkListBoxRow" => {
                Box::new(UiRow {
                    paint: self.clone(),
                    node: n,
                })
                .build(b)
            }
            "AdwBottomSheet" => {
                let mut e = col();
                if let Some(c) = self.slot(n, "content") {
                    e = e.child(self.fill(c, b));
                }
                let open = self.flag(n, "open", false);
                let part = self.slot(n, if open { "sheet" } else { "bottom-bar" });
                match part.filter(|c| self.visible(*c)) {
                    Some(c) => {
                        let sheet = col()
                            .w_full()
                            .corners([15.0, 15.0, 0.0, 0.0])
                            .fill(s.dialog_bg);
                        e.child(sheet.child(self.child(c, Flow::Down, b)))
                    }
                    None => e,
                }
            }
            "AdwSidebar" => self.sidebar(n, b),
            // A widget of the app's own, or one that isn't known: what it has inside.
            "GtkWidget" => {
                let all = self.children(n, None).into_iter();
                all.fold(col().items_stretch(), |e, c| {
                    e.child(self.child(c, Flow::Down, b))
                })
            }
            _ => match self.inner(n) {
                Some(c) => col().child(self.fill(c, b)),
                None => el(),
            },
        }
    }

    fn sidebar<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let mut e = col()
            .pt(6.0)
            .pb(4.0)
            .role("listbox")
            .label("Sidebar")
            .focus_group();
        let (mut index, selected) = (0, self.num(n, "selected", 0.0) as usize);
        for (i, section) in self.children(n, None).into_iter().enumerate() {
            let title = self.text(section, "title");
            if !title.is_empty() {
                let title = text(title).font(s.heading()).color(s.fg);
                e = e.child(title.px(12.0).pb(12.0).pt(if i > 0 { 12.0 } else { 0.0 }));
            } else if i > 0 {
                e = e.child(el().h(1.0).mx(6.0).my(6.0).fill(s.border()));
            }
            for item in self.children(section, None) {
                let (at, paint) = (index, self.clone());
                index += 1;
                let on = at == selected;
                let title = self.text(item, "title");
                let row = row()
                    .key(self.key(item))
                    .items_center()
                    .gap(12.0)
                    .min_h(42.0)
                    .px(14.0);
                let row = row
                    .mx(6.0)
                    .mb(2.0)
                    .radius(9.0)
                    .fill(s.tint(if on { 0.1 } else { 0.0 }));
                let row = row
                    .hover(s.tint(if on { 0.13 } else { 0.07 }))
                    .press(s.tint(0.16));
                let row = row.child(symbolic(&self.string(item, "icon-name"), 16.0, s.fg));
                let row = row.child(text(title.clone()).font(s.body()).truncate().a11y_hidden());
                let row = row
                    .role("option")
                    .label(title)
                    .a11y_selected(on)
                    .focusable(true);
                e = e.child(row.on_press(b.press(move |app: &mut A, ev| {
                    paint.change(app, ev, n, "selected", at as f64);
                    let key = paint.key(item);
                    paint.emit(app, ev, n, "activated", Some(&key));
                })));
            }
        }
        e
    }

    /// The accessible name of a control that has no text of its own.
    fn name(&self, n: NodeId) -> String {
        let own = [ACCESSIBLE_LABEL, "tooltip-text", "label"].map(|p| self.string(n, p));
        if let Some(own) = own.into_iter().find(|s| !s.is_empty()) {
            return own;
        }
        let mut at = self.node(n).parent;
        while let Some(p) = at {
            if self.node(p).base().ends_with("Row") {
                return self.text(p, "title");
            }
            at = self.node(p).parent;
        }
        self.string(n, "placeholder-text")
    }

    fn color(&self, n: NodeId, s: &Style) -> rune::Color {
        let is = |names: &[&str]| names.iter().any(|c| self.has_style(n, c));
        if is(&["dim-label", "dimmed"]) {
            s.dimmed()
        } else if is(&["accent"]) {
            s.accent
        } else if is(&["error"]) {
            s.destructive
        } else if is(&["warning"]) {
            s.warning
        } else if is(&["success"]) {
            s.success
        } else {
            s.fg
        }
    }

    /// Whether a widget is as wide as the window lets it be, and not as it would like to be.
    fn stretched(&self, n: NodeId) -> bool {
        let mut at = Some(n);
        while let Some(n) = at {
            if !matches!(self.string(n, "halign").as_str(), "" | "fill") {
                return false;
            }
            at = self.node(n).parent;
            let Some(parent) = at.map(|p| self.node(p)) else {
                break;
            };
            let across = parent.base() == "GtkBox"
                && self.string(at.unwrap_or(n), "orientation") != "vertical";
            if across && !self.expands(n, "hexpand") {
                return false;
            }
        }
        true
    }

    fn label(&self, n: NodeId, s: &Style) -> El {
        let styles = [
            ("title-1", LabelStyle::Title1),
            ("title-2", LabelStyle::Title2),
            ("title-3", LabelStyle::Title3),
            ("title-4", LabelStyle::Title4),
            ("body", LabelStyle::Paragraph),
            ("heading", LabelStyle::Heading),
            ("caption", LabelStyle::Caption),
            ("caption-heading", LabelStyle::CaptionHeading),
            ("numeric", LabelStyle::Numeric),
            ("monospace", LabelStyle::Monospace),
        ];
        let style = styles.iter().find(|(c, _)| self.has_style(n, c));
        let style = style.map_or(LabelStyle::Body, |(_, s)| *s);
        let shown = if self.node(n).base() == "GtkInscription" {
            "text"
        } else {
            "label"
        };
        // How the rows of libadwaita draw their own subtitle.
        let small = self.has_style(n, "subtitle");
        let mut font = if small { s.smaller() } else { s.label(style) };
        // Its family goes with the size and weight of another style.
        if self.has_style(n, "monospace") {
            font.family = rune::Family::Mono;
        }
        let em = font.size;
        let color = if small { s.dimmed() } else { self.color(n, s) };
        let e = text(self.text(n, shown)).font(font).color(color);
        let title = [
            LabelStyle::Title1,
            LabelStyle::Title2,
            LabelStyle::Title3,
            LabelStyle::Title4,
        ];
        let e = if title.contains(&style) {
            e.role("heading")
        } else {
            e
        };
        let x = self.num(n, "xalign", 0.5);
        let e = e.align(if x < 0.25 {
            Align::Start
        } else if x > 0.75 {
            Align::End
        } else {
            Align::Center
        });
        let e = e.align_y(Align::Center);
        let limit = self.num(n, "max-width-chars", -1.0) as f32;
        let e = if self.flag(n, "wrap", false) {
            if limit > 0.0 && !self.stretched(n) {
                e.wrap().max_w(limit * em * CHAR_WIDTH)
            } else {
                e.wrap()
            }
        } else {
            e.truncate()
        };
        if self.flag(n, "selectable", false) {
            e.selectable(true)
        } else {
            e
        }
    }

    fn line<A: UiApp>(&self, n: NodeId, class: &str, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let wraps = class != "GtkBox";
        let down = !wraps && self.string(n, "orientation") == "vertical";
        let gap = match class {
            "AdwWrapBox" => self.num(n, "child-spacing", 0.0),
            "GtkFlowBox" => self.num(n, "column-spacing", 0.0),
            _ => self.num(n, "spacing", 0.0),
        };
        let gap = gap + self.theme_spacing(n);
        let flow = if down { Flow::Down } else { Flow::Across };
        let e = if down { col() } else { row() };
        let gap = if self.has_style(n, "linked") {
            1.0
        } else {
            gap as f32
        };
        let mut e = e.gap(gap).items_stretch();
        // Boxes rows are made of, spaced by libadwaita's stylesheet rather than by properties.
        if self.has_style(n, "header") && !down {
            e = e.min_h(50.0).px(12.0).gap(6.0);
        } else if self.has_style(n, "title") && down {
            e = e.gap(3.0).py(6.0).justify_center();
        } else if self.has_style(n, "suffixes") || self.has_style(n, "prefixes") {
            e = e.gap(6.0);
        } else if self.has_style(n, "frame") {
            e = e.radius(CARD_RADIUS).border(1.0, s.border());
        }
        if wraps {
            e = e.flex_wrap();
        }
        let homogeneous = self.flag(n, "homogeneous", false);
        let across = self.num(n, "max-children-per-line", 0.0) as usize;
        if class == "GtkFlowBox" && homogeneous && across > 0 {
            let children = self.children(n, None);
            let columns = vec![GridTrack::fr(1.0); across.min(children.len()).max(1)];
            let grid = el().grid_columns(&columns).gap(gap);
            return children.into_iter().enumerate().fold(grid, |e, (i, c)| {
                let c = self.child(c, Flow::Down, b);
                e.child(c.grid_place(i % across, 1, i / across, 1))
            });
        }
        for (kind, c) in self.node(n).children.clone() {
            if kind.is_some() || !self.visible(c) {
                continue;
            }
            let c = self.child(c, flow, b);
            e = e.child(if homogeneous && !down {
                c.w(0.0).grow(1.0)
            } else {
                c
            });
        }
        e
    }

    /// What libadwaita's stylesheet adds to the spacing of a box in a status page.
    fn theme_spacing(&self, n: NodeId) -> f64 {
        let up = |n: NodeId| {
            let parent = self.node(n).parent?;
            Some((parent, self.node(parent).base()))
        };
        let Some((parent, class)) = up(n) else {
            return 0.0;
        };
        let in_clamp = |n| {
            up(n).is_some_and(|(clamp, class)| {
                class == "AdwClamp" && up(clamp).is_some_and(|(_, c)| c == "AdwStatusPage")
            })
        };
        if in_clamp(n) {
            36.0
        } else if class == "GtkBox" && in_clamp(parent) {
            12.0
        } else {
            0.0
        }
    }

    fn center_box<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let down = self.string(n, "orientation") == "vertical";
        let flow = if down { Flow::Down } else { Flow::Across };
        let mut part = |slot: &str, kind: &str| {
            let c = self
                .slot(n, slot)
                .or_else(|| self.children(n, Some(kind)).first().copied());
            c.filter(|c| self.visible(*c))
                .map(|c| self.child(c, flow, b))
        };
        let start = part("start-widget", "start");
        let center = part("center-widget", "center");
        let end = part("end-widget", "end");
        // Expanding, the center takes what the sides leave.
        let greedy = self
            .slot(n, "center-widget")
            .or_else(|| self.children(n, Some("center")).first().copied())
            .is_some_and(|c| self.expands(c, if down { "vexpand" } else { "hexpand" }));
        let side = |c: Option<El>, last: bool| {
            let e = if down { col() } else { row() }.items_stretch();
            if greedy {
                return c.into_iter().fold(e, El::child);
            }
            let e = e.grow(1.0);
            let e = if down { e } else { e.w(0.0).shrink() };
            let e = if last { e.justify_end() } else { e };
            c.into_iter().fold(e, El::child)
        };
        let e = if down { col() } else { row() }.items_stretch();
        let e = e.child(side(start, false));
        center.into_iter().fold(e, El::child).child(side(end, true))
    }

    fn grid<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let mut children = self.children(n, None);
        let at = |c: NodeId, name: &str, default: f64| {
            let layout = &self.node(c).layout;
            let v = layout
                .iter()
                .find(|(p, _)| p == name)
                .and_then(|(_, v)| number(v));
            v.unwrap_or(default).clamp(0.0, 200.0) as usize
        };
        // Tab goes by where they are, not by their order in the file.
        children.sort_by_key(|c| (at(*c, "row", 0.0), at(*c, "column", 0.0)));
        let columns = children
            .iter()
            .map(|c| at(*c, "column", 0.0) + at(*c, "column-span", 1.0).max(1));
        let columns = columns.max().unwrap_or(1);
        let same = self.flag(n, "column-homogeneous", false);
        let mut wide = vec![same; columns];
        for c in &children {
            if self.expands(*c, "hexpand") {
                wide[at(*c, "column", 0.0)] = true;
            }
        }
        let tracks: Vec<_> = wide
            .iter()
            .map(|w| {
                if *w {
                    GridTrack::fr(1.0)
                } else {
                    GridTrack::auto()
                }
            })
            .collect();
        let gap = self
            .num(n, "column-spacing", 0.0)
            .max(self.num(n, "row-spacing", 0.0));
        children
            .into_iter()
            .fold(el().grid_columns(&tracks).gap(gap as f32), |e, c| {
                let place = (at(c, "column", 0.0), at(c, "column-span", 1.0).max(1));
                let (row, rows) = (at(c, "row", 0.0), at(c, "row-span", 1.0).max(1));
                let cell = self.child(c, Flow::Down, b);
                // A label is in the middle of its cell, beside a taller field.
                let label = self.node(c).base() == "GtkLabel";
                let cell = if label && self.string(c, "valign").is_empty() {
                    col().justify_center().child(cell)
                } else {
                    cell
                };
                e.child(cell.grid_place(place.0, place.1, row, rows))
            })
    }

    fn button<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let key = self.key(n);
        let (label, icon) = (self.text(n, "label"), self.string(n, "icon-name"));
        let is = |c: &str| self.has_style(n, c);
        let active = self.node(n).base() == "GtkToggleButton" && self.flag(n, "active", false);
        let in_bar = self
            .node(n)
            .parent
            .is_some_and(|p| self.node(p).base().ends_with("HeaderBar"));
        let style = if is("suggested-action") {
            ButtonStyle::Suggested
        } else if is("destructive-action") {
            ButtonStyle::Destructive
        } else if is("flat") || in_bar && label.is_empty() || self.node(n).base() == "GtkLinkButton"
        {
            ButtonStyle::Flat
        } else {
            ButtonStyle::Regular
        };
        let mut content = None;
        let button = match self
            .slot(n, "child")
            .or_else(|| self.children(n, None).first().copied())
        {
            Some(c) if self.node(c).base() == "AdwButtonContent" => {
                let mut button = Button::new(key, self.text(c, "label"));
                button.set_icon(self.string(c, "icon-name"));
                button
            }
            Some(c) => {
                // Text in a button is bold.
                b.style.weight = 700.0;
                content = Some(self.child(c, Flow::Across, b));
                b.style.weight = 400.0;
                Button::new(key, "")
            }
            None if !icon.is_empty() => Button::icon(key, icon, self.name(n)),
            None => Button::new(key, label),
        };
        let button = if is("pill") { button.pill() } else { button };
        let paint = self.clone();
        let link = (self.node(n).base() == "GtkLinkButton").then(|| self.string(n, "uri"));
        let button = button.style(style).enabled(self.enabled(n)).on_press(
            move |app: &mut A, ev| match &link {
                Some(uri) => {
                    if ev.tx.open_url(uri).is_err() {
                        ev.toast("Couldn’t open the link");
                    }
                }
                None => paint.activate(app, ev, n),
            },
        );
        let mut e = button.build(b);
        if let Some(content) = content {
            // In place of the empty label.
            e = e.label(self.name(n)).child(content).gap(0.0).px(10.0);
        }
        if active {
            e = e.fill(b.style.tint(0.3)).checked(true);
        }
        if is("circular") { e.radius(999.0) } else { e }
    }

    fn menu_button<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let model = self.slot(n, "menu-model").or_else(|| {
            let popover = self.slot(n, "popover")?;
            self.slot(popover, "menu-model")
        });
        let menu = model.map_or_else(Menu::new, |m| self.menu(m, Menu::new(), true));
        let (label, icon) = (self.text(n, "label"), self.string(n, "icon-name"));
        let split = self.node(n).base() == "AdwSplitButton";
        let key = if split {
            format!("{}-menu", self.key(n))
        } else {
            self.key(n)
        };
        let button = if split {
            let menu = MenuButton::icon(key, "pan-down-symbolic", "More Options", menu);
            if self.has_style(n, "flat") {
                menu
            } else {
                menu.raised()
            }
        } else if !label.is_empty() {
            MenuButton::new(key, label, menu)
        } else {
            let primary = self.flag(n, "primary", false);
            let icon = if icon.is_empty() {
                if primary {
                    "open-menu-symbolic"
                } else {
                    "pan-down-symbolic"
                }
                .to_owned()
            } else {
                icon
            };
            let name = Some(self.name(n)).filter(|t| !t.is_empty());
            let button = MenuButton::icon(key, icon, name.unwrap_or_else(|| "Menu".into()), menu);
            let mut up = self.node(n).parent;
            let mut in_bar = false;
            while let Some(p) = up.filter(|_| !in_bar) {
                in_bar = self.node(p).base().ends_with("HeaderBar");
                up = self.node(p).parent;
            }
            if in_bar || self.has_style(n, "flat") {
                button
            } else {
                button.raised()
            }
        };
        let popover = self.slot(n, "popover").filter(|_| model.is_none());
        let button = match popover.and_then(|p| self.inner(p)) {
            Some(c) => button.popover(UiChild {
                paint: self.clone(),
                node: c,
            }),
            None => button,
        };
        let e = Box::new(button).build(b);
        if self.has_style(n, "circular") {
            e.radius(999.0)
        } else {
            e
        }
    }

    fn menu<A: UiApp>(&self, n: NodeId, menu: Menu<A>, top: bool) -> Menu<A> {
        let children = self.children(n, None).into_iter().enumerate();
        children.fold(menu, |menu, (i, c)| match self.node(c).base() {
            "item" => {
                let paint = self.clone();
                menu.item(self.text(c, "label"), move |app: &mut A, ev| {
                    paint.action(app, ev, c)
                })
            }
            // A submenu's commands are shown in place, under a line.
            _ => {
                let menu = if i > 0 && top { menu.section() } else { menu };
                self.menu(c, menu, false)
            }
        })
    }

    /// Value, range, step and decimals, from the `adjustment` or the properties themselves.
    fn adjustment(&self, n: NodeId) -> (f64, (f64, f64), f64, usize) {
        let from = self.slot(n, "adjustment").unwrap_or(n);
        let value = match self.get(n, "value") {
            Some(v) => number(&v).unwrap_or(0.0),
            None => self.num(from, "value", 0.0),
        };
        let range = (self.num(from, "lower", 0.0), self.num(from, "upper", 0.0));
        let range = if range.1 > range.0 {
            range
        } else {
            (range.0, range.0 + 100.0)
        };
        let step = self.num(from, "step-increment", 1.0);
        (
            value.clamp(range.0, range.1),
            range,
            step,
            self.num(n, "digits", 0.0).clamp(0.0, 9.0) as usize,
        )
    }

    fn scale<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let (value, range, ..) = self.adjustment(n);
        let paint = self.clone();
        let slider = Slider::new(self.key(n), self.name(n), value, range).enabled(self.enabled(n));
        let slider = Box::new(slider.on_change(move |app: &mut A, v, ev| {
            paint.change(app, ev, n, "value", v);
            paint.emit(app, ev, n, "value-changed", None);
            paint.emit(app, ev, n, "change-value", None);
        }));
        let marks: Vec<_> = self
            .node(n)
            .marks
            .iter()
            .filter_map(|m| m.label.clone())
            .collect();
        let e = col().min_w(160.0).child(slider.build(b).w_full());
        if marks.is_empty() {
            return e;
        }
        let mark = |m: String| text(m).font(s.smaller()).color(s.dimmed()).a11y_hidden();
        e.child(
            row()
                .justify_between()
                .children(marks.into_iter().map(mark)),
        )
    }

    fn entry<A: UiApp>(&self, n: NodeId, class: &str, b: &mut Build<'_, A>) -> El {
        let paint = self.clone();
        let entry = Entry::new(self.key(n), self.name(n), self.string(n, "text"));
        let entry = entry
            .placeholder(self.string(n, "placeholder-text"))
            .enabled(self.enabled(n));
        let entry = match class {
            "GtkSearchEntry" => entry.icon("edit-find-symbolic"),
            "GtkPasswordEntry" => entry.secret(),
            _ if !self.flag(n, "visibility", true) => entry.secret(),
            _ => entry,
        };
        let entry = entry.error(self.has_style(n, "error"));
        let entry = match self.string(n, "secondary-icon-name") {
            icon if icon.is_empty() => entry,
            icon => entry.end_icon(icon, self.string(n, "secondary-icon-tooltip-text")),
        };
        let typing = self.clone();
        let entry = entry.on_change(move |app: &mut A, typed, ev| {
            if typed != typing.string(n, "text") {
                if typing.node(n).base() == "GtkComboBox" {
                    app.ui().set_node(n, "active", Value::Number(-1.0));
                }
                typing.change(app, ev, n, "text", typed);
                typing.emit(app, ev, n, "changed", None);
                typing.emit(app, ev, n, "search-changed", None);
            }
        });
        let activated = paint.clone();
        let entry = entry.on_apply(move |app: &mut A, typed, ev| {
            if typed != paint.string(n, "text") {
                paint.change(app, ev, n, "text", typed);
                paint.emit(app, ev, n, "changed", None);
                paint.emit(app, ev, n, "search-changed", None);
            }
        });
        let entry = entry.on_activate(move |app: &mut A, ev| {
            activated.emit(app, ev, n, "activate", None);
        });
        Box::new(entry).build(b)
    }

    /// A field with the strings of the model in a menu beside it (`has-entry`). Its `text` is
    /// what is typed or picked, and `active` the string picked, or -1.
    fn combo_box<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let entry = self.entry(n, "GtkEntry", b).grow(1.0).shrink();
        let choices = self.choices(n);
        if choices.is_empty() {
            return entry;
        }
        let pick = |menu: Menu<A>, (i, choice): (usize, Choice)| {
            let (paint, text) = (self.clone(), choice.label.clone());
            menu.item(choice.label, move |app: &mut A, ev| {
                app.ui().set_node(n, "active", Value::Number(i as f64));
                app.ui().set_node(n, "text", Value::String(text.clone()));
                paint.emit(app, ev, n, "changed", None);
            })
        };
        let menu = choices.into_iter().enumerate().fold(Menu::new(), pick);
        let key = format!("{}-menu", self.key(n));
        let button = MenuButton::icon(key, "pan-down-symbolic", self.name(n), menu);
        let button = Box::new(button.raised()).build(b);
        row().gap(3.0).items_center().child(entry).child(button)
    }

    /// A `GtkDialog`: its title, its content and its buttons in a row.
    fn old_dialog<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let mut bar = HeaderBar::new(self.text(n, "title"));
        bar.buttons = false;
        let mut e = col().child(Box::new(bar).build(b));
        let mut buttons = row().gap(6.0).justify_end().px(18.0).pb(18.0);
        for (kind, c) in self.node(n).children.clone() {
            if !self.visible(c) {
                continue;
            }
            if kind.as_deref() == Some("action") {
                buttons = buttons.child(self.child(c, Flow::Across, b));
            } else {
                e = e.child(self.child(c, Flow::Down, b));
            }
        }
        e.child(buttons)
    }

    /// The strings of a drop-down.
    fn choices(&self, n: NodeId) -> Vec<Choice> {
        let strings = |n| match self.get(n, "strings") {
            Some(Value::List(l)) => Some(l.iter().map(plain).collect::<Vec<_>>()),
            _ => None,
        };
        let model = self.slot(n, "model").unwrap_or(n);
        let items = || {
            self.node(model)
                .items
                .iter()
                .map(|i| i.text.clone())
                .collect()
        };
        // What the app set wins over the file's model.
        let all = strings(n)
            .or_else(|| strings(model))
            .unwrap_or_else(items)
            .into_iter()
            .enumerate();
        all.map(|(i, text)| Choice::new(i.to_string(), text))
            .collect()
    }

    fn combo_row<A: UiApp>(&self, n: NodeId) -> Box<dyn Row<A>> {
        let paint = self.clone();
        let choices = self.choices(n);
        // Nothing to show until the app fills the model.
        let selected = self.num(n, "selected", 0.0).to_string();
        let selected = choices
            .iter()
            .find(|c| c.id == selected)
            .map(|c| c.id.clone());
        let mut row = ComboRow::new(self.key(n), self.title(n), choices)
            .enabled(self.enabled(n))
            .selected(selected.unwrap_or_default())
            .on_select(move |app: &mut A, id, ev| {
                let index: f64 = id.parse().unwrap_or(0.0);
                paint.change(app, ev, n, "selected", index);
                paint.emit(app, ev, n, "notify::selected-item", None);
                paint.emit(app, ev, n, "changed", None);
            });
        if let Some(subtitle) = self.subtitle(n) {
            row = row.subtitle(subtitle);
        }
        let icon = self.string(n, "icon-name");
        if !icon.is_empty() {
            row = row.icon(icon);
        }
        Box::new(row)
    }

    fn spin_row<A: UiApp>(&self, n: NodeId) -> Box<dyn Row<A>> {
        let (value, range, step, digits) = self.adjustment(n);
        let paint = self.clone();
        let mut row = SpinRow::new(self.key(n), self.title(n), range.0, range.1)
            .enabled(self.enabled(n))
            .value(value)
            .step(step, digits)
            .on_change(move |app: &mut A, v, ev| {
                paint.change(app, ev, n, "value", v);
                paint.emit(app, ev, n, "value-changed", None);
            });
        if let Some(subtitle) = self.subtitle(n) {
            row = row.subtitle(subtitle);
        }
        let icon = self.string(n, "icon-name");
        if !icon.is_empty() {
            row = row.icon(icon);
        }
        Box::new(row)
    }

    fn title(&self, n: NodeId) -> String {
        self.text(n, "title")
    }

    fn subtitle(&self, n: NodeId) -> Option<String> {
        Some(self.text(n, "subtitle")).filter(|s| !s.is_empty())
    }

    fn toggle_group<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let toggles: Vec<_> = self
            .node(n)
            .children
            .iter()
            .map(|(_, c)| *c)
            .filter(|c| self.node(*c).base() == "AdwToggle")
            .collect();
        let id = |i: usize, t: NodeId| {
            Some(self.string(t, "name"))
                .filter(|s| !s.is_empty())
                .unwrap_or(i.to_string())
        };
        let choices = toggles.iter().enumerate().map(|(i, t)| {
            let label = [self.text(*t, "label"), self.string(*t, "tooltip")];
            let label = label
                .into_iter()
                .find(|l| !l.is_empty())
                .unwrap_or_default();
            let choice = Choice::new(id(i, *t), label);
            // A label is shown rather than the icon when there are both.
            match self.string(*t, "icon-name") {
                icon if !icon.is_empty() && self.text(*t, "label").is_empty() => choice.icon(icon),
                _ => choice,
            }
        });
        let choices: Vec<_> = choices.collect();
        let active = match self.get(n, "active-name") {
            Some(v) => plain(&v),
            None => match toggles.get(self.num(n, "active", 0.0) as usize) {
                Some(t) => id(self.num(n, "active", 0.0) as usize, *t),
                None => String::new(),
            },
        };
        let ids: Vec<_> = choices.iter().map(|c| c.id.clone()).collect();
        let paint = self.clone();
        let group = ToggleGroup::new(self.key(n), self.name(n), choices)
            .active(active)
            .enabled(self.enabled(n))
            .on_select(move |app: &mut A, id, ev| {
                let index = ids.iter().position(|i| *i == id).unwrap_or(0);
                app.ui().set_node(n, "active", Value::Number(index as f64));
                paint.change(app, ev, n, "active-name", id);
                paint.emit(app, ev, n, "notify::active", None);
            });
        let group = if self.has_style(n, "flat") {
            group.flat()
        } else {
            group
        };
        let group = if self.has_style(n, "round") {
            group.round()
        } else {
            group
        };
        let group = if self.flag(n, "homogeneous", false) {
            group.homogeneous()
        } else {
            group
        };
        group.build(b)
    }

    /// The pages of a stack, with the name each goes by.
    fn stack_pages(&self, stack: NodeId) -> Vec<(String, NodeId)> {
        let pages = self.children(stack, None).into_iter().enumerate();
        let name = |i: usize, p| {
            Some(self.string(p, "name"))
                .filter(|s| !s.is_empty())
                .unwrap_or(i.to_string())
        };
        pages.map(|(i, p)| (name(i, p), p)).collect()
    }

    fn stack_page(&self, stack: NodeId) -> Option<NodeId> {
        let pages = self.stack_pages(stack);
        let shown = self.string(stack, "visible-child-name");
        let child = self.slot(stack, "visible-child");
        let holds = |p: NodeId| Some(p) == child || self.inner(p) == child;
        let named = pages.iter().find(|(name, _)| *name == shown);
        let found = named.or_else(|| pages.iter().find(|(_, p)| child.is_some() && holds(*p)));
        found.or(pages.first()).map(|(_, p)| *p)
    }

    fn switcher<A: UiApp>(&self, n: NodeId, class: &str, b: &mut Build<'_, A>) -> El {
        let bar = class == "AdwViewSwitcherBar";
        if bar && !self.flag(n, "reveal", false) {
            return el();
        }
        let Some(stack) = self.slot(n, "stack") else {
            return el();
        };
        let views = self.stack_pages(stack).into_iter().map(|(name, p)| {
            let view = View::new(name, self.stack_title(p));
            let icon = self.string(p, "icon-name");
            if icon.is_empty() || class == "GtkStackSwitcher" {
                view
            } else {
                view.icon(icon)
            }
        });
        let active = self.stack_page(stack);
        let pages = self.stack_pages(stack);
        let active = pages
            .iter()
            .find(|(_, p)| Some(*p) == active)
            .map(|(name, _)| name.clone());
        let paint = self.clone();
        let select = move |app: &mut A, id: String, ev: &mut Event<'_>| {
            paint.change(app, ev, stack, "visible-child-name", id);
            paint.emit(app, ev, stack, "notify::visible-child", None);
        };
        if class == "AdwInlineViewSwitcher" || class == "GtkStackSwitcher" {
            let choices: Vec<_> = views.map(|v| Choice::new(v.id, v.title)).collect();
            let group = ToggleGroup::new(self.key(n), "View", choices);
            let group = if self.flag(n, "homogeneous", false) {
                group.homogeneous()
            } else {
                group
            };
            return group
                .active(active.unwrap_or_default())
                .on_select(select)
                .build(b);
        }
        let switcher = ViewSwitcher::new(views, active.unwrap_or_default()).on_select(select);
        let e = Box::new(if bar { switcher.narrow() } else { switcher }).build(b);
        // GTK gives it the height of the header bar; the buttons keep their own.
        if bar { e } else { row().center().child(e) }
    }

    fn stack_title(&self, page: NodeId) -> String {
        self.text(page, "title")
    }

    fn tab_bar<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let Some(view) = self.slot(n, "view") else {
            return el();
        };
        let pages = self.stack_pages(view);
        let active = self.stack_page(view);
        let id = pages
            .iter()
            .find(|(_, p)| Some(*p) == active)
            .map(|(name, _)| name.clone());
        let tabs: Vec<_> = pages
            .iter()
            .map(|(name, p)| View::new(name.clone(), self.stack_title(*p)))
            .collect();
        let (paint, close) = (self.clone(), self.clone());
        let bar = TabBar::new(tabs, id.unwrap_or_default())
            .on_select(move |app: &mut A, id, ev| {
                paint.change(app, ev, view, "visible-child-name", id);
            })
            .on_close(move |app: &mut A, id, ev| {
                if let Some((_, page)) = pages.iter().find(|(name, _)| *name == id) {
                    close.change(app, ev, *page, "visible", false);
                    close.emit(app, ev, view, "close-page", Some(&id));
                }
            });
        Box::new(bar).build(b)
    }

    fn carousel<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let paint = self.clone();
        let at = self.num(n, "position", 0.0).max(0.0) as usize;
        // GtkBuilder's carousel has no dots of its own: an indicator widget draws them.
        let carousel = Carousel::new(at).dots(false);
        let carousel = carousel.on_change(move |app: &mut A, i, ev| {
            paint.change(app, ev, n, "position", i as f64);
            paint.emit(app, ev, n, "page-changed", None);
        });
        let pages = self.children(n, None).into_iter();
        let page = |c: Carousel<A>, node| {
            c.page(UiFill {
                paint: self.clone(),
                node,
            })
        };
        Box::new(pages.fold(carousel, page)).build(b)
    }

    /// The dots (or lines) of the carousel that an indicator is for.
    fn indicator(&self, n: NodeId, s: &Style) -> El {
        let Some(carousel) = self.slot(n, "carousel") else {
            return el();
        };
        let count = self.children(carousel, None).len();
        let at = self.num(carousel, "position", 0.0).max(0.0) as usize;
        let lines = self.node(n).base() == "AdwCarouselIndicatorLines";
        let mark = |i: usize| {
            let fill = s.tint(if i == at { 0.9 } else { 0.3 });
            let mark = match (lines, i == at) {
                (true, _) => el().size(35.0, 3.0).radius(1.5),
                (false, true) => el().size(8.0, 8.0).radius(4.0),
                (false, false) => el().size(6.0, 6.0).radius(3.0),
            };
            mark.fill(fill)
        };
        let room = if lines { 35.0 } else { 8.0 };
        let marks = (0..count).map(|i| row().w(room).center().child(mark(i)));
        let marks = row().items_center().gap(7.0).children(marks);
        marks
            .role("status")
            .label(format!("Page {} of {count}", (at + 1).min(count)))
    }

    fn row(&self, node: NodeId) -> UiRow {
        UiRow {
            paint: self.clone(),
            node,
        }
    }

    fn list_box<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let rows = self.children(n, None);
        let carded = self.has_style(n, "boxed-list") || self.has_style(n, "boxed-list-separate");
        if carded {
            let group = PreferencesGroup::new().rows(rows.into_iter().map(|r| self.row(r)));
            return group.build_keyed(self.key(n), b);
        }
        let sidebar = self.has_style(n, "navigation-sidebar");
        let e = if sidebar { col().py(6.0) } else { col() };
        rows.into_iter().fold(e, |e, r| {
            let r = self.draw(r, b).radius(if sidebar { 9.0 } else { 0.0 });
            e.child(if sidebar {
                r.mx(6.0).mb(2.0).min_h(36.0)
            } else {
                r
            })
        })
    }

    fn group_of_rows<A: UiApp>(&self, n: NodeId, _: &Build<'_, A>) -> PreferencesGroup<A> {
        let mut group = PreferencesGroup::new().name(n.to_string());
        let (title, description) = (self.text(n, "title"), self.text(n, "description"));
        if !title.is_empty() {
            group = group.title(title);
        }
        if !description.is_empty() {
            group = group.description(description);
        }
        let suffix = self.slot(n, "header-suffix");
        let suffix = suffix.or_else(|| self.children(n, Some("header-suffix")).first().copied());
        if let Some(node) = suffix {
            group = group.suffix(UiChild {
                paint: self.clone(),
                node,
            });
        }
        for c in self.children(n, None) {
            let is_row = self.node(c).base().ends_with("Row");
            group = if is_row {
                group.row(self.row(c))
            } else {
                // Other widgets go under the card, without one of their own.
                group.widget(UiBelow(UiChild {
                    paint: self.clone(),
                    node: c,
                }))
            };
        }
        group
    }

    fn preferences_page<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let mut content = col().gap(24.0).px(12.0).py(24.0);
        let mut up = self.node(n).parent;
        let mut nested = false;
        while let Some(p) = up.filter(|_| !nested) {
            nested = self.node(p).base() == "AdwPreferencesPage";
            up = self.node(p).parent;
        }
        if !nested {
            content = content.w(clamped(b.pane)).self_center();
        }
        let description = self.text(n, "description");
        if !description.is_empty() {
            content = content.child(
                text(description)
                    .font(b.style.body())
                    .wrap()
                    .align(Align::Center),
            );
        }
        for c in self.children(n, None) {
            content = content.child(self.child(c, Flow::Down, b));
        }
        if nested {
            // The page around it scrolls.
            return content.w_full();
        }
        let scroll = col().key(format!("{}-scroll", self.key(n))).min_h(0.0);
        let scroll = scroll
            .scroll(rune::ScrollSpec::default())
            .overscroll_behavior(rune::OverscrollBehavior::None)
            .child(content);
        match self.slot(n, "banner").filter(|c| self.visible(*c)) {
            Some(banner) => {
                let banner = self.child(banner, Flow::Down, b);
                col().child(banner).child(scroll.grow(1.0).shrink())
            }
            None => scroll,
        }
    }

    /// Pages to switch between when there are several.
    fn preferences_dialog<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let pages = self.stack_pages(n);
        let title = Some(self.text(n, "title")).filter(|t| !t.is_empty());
        let mut bar = HeaderBar::new(title.unwrap_or_else(|| "Preferences".into()));
        if pages.len() > 1 {
            let views = pages.iter().map(|(name, p)| {
                View::new(name.clone(), self.stack_title(*p)).icon(self.string(*p, "icon-name"))
            });
            let active = pages.iter().find(|(_, p)| Some(*p) == self.stack_page(n));
            let paint = self.clone();
            let active = active.map(|(name, _)| name.clone()).unwrap_or_default();
            bar = bar.title_widget(ViewSwitcher::new(views, active).on_select(
                move |app: &mut A, id, ev| paint.change(app, ev, n, "visible-child-name", id),
            ));
        }
        let e = col().child(Box::new(bar).build(b));
        match self.stack_page(n) {
            Some(page) => e.child(self.fill(page, b)),
            None => e,
        }
    }

    fn header_bar<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        // The title of the nearest page, dialog or window.
        let (mut title, mut at) = (String::new(), self.node(n).parent);
        while let Some(p) = at {
            title = self.text(p, "title");
            let class = self.node(p).base();
            if class.ends_with("NavigationPage")
                || class.ends_with("Dialog")
                || class.ends_with("Window")
            {
                break;
            }
            at = self.node(p).parent;
        }
        let widget = self
            .slot(n, "title-widget")
            .or_else(|| self.children(n, Some("title")).first().copied());
        // A widget takes the place of the title also while it is hidden.
        let titled = self.flag(n, "show-title", true) && widget.is_none();
        let mut bar = HeaderBar::new(if titled { title } else { String::new() });
        bar.buttons = self.flag(n, "show-end-title-buttons", true);
        if let Some(node) = widget.filter(|t| self.visible(*t)) {
            bar = bar.title_widget(UiChild {
                paint: self.clone(),
                node,
            });
        }
        let shown = |c: &&(Option<String>, NodeId)| self.visible(c.1);
        let children: Vec<_> = self
            .node(n)
            .children
            .iter()
            .filter(shown)
            .cloned()
            .collect();
        let child = |node| UiChild {
            paint: self.clone(),
            node,
        };
        for (kind, node) in &children {
            if !matches!(kind.as_deref(), Some("end" | "title")) {
                bar = bar.start(child(*node));
            }
        }
        // The first one packed at the end is the outermost.
        for (kind, node) in children.iter().rev() {
            if kind.as_deref() == Some("end") {
                bar = bar.end(child(*node));
            }
        }
        Box::new(bar).build(b)
    }

    fn navigation_view<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let stack = self.pushed(n);
        let Some(top) = stack.last() else { return el() };
        if stack.len() > 1 {
            let paint = self.clone();
            b.back = Some(Rc::new(move |app: &mut A, ev| paint.pop(app, ev, n)));
        }
        let e = col().child(self.fill(*top, b));
        b.back = None;
        e
    }

    fn split_view<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let overlay = self.node(n).base() == "AdwOverlaySplitView";
        let (sidebar, content) = (self.slot(n, "sidebar"), self.slot(n, "content"));
        let collapsed = self.flag(n, "collapsed", false);
        let in_content = self.flag(n, "show-content", false);
        let open =
            !overlay && !(collapsed && in_content) || overlay && self.flag(n, "show-sidebar", true);
        let (edges, pane) = (b.edges, b.pane);
        let share = self.num(n, "sidebar-width-fraction", 0.25) as f32;
        let low = self.num(n, "min-sidebar-width", 180.0) as f32;
        let high = self.num(n, "max-sidebar-width", 280.0) as f32;
        let width = (pane * share).max(low).min(high.max(low));
        let alone = collapsed && !overlay;
        let mut e = row().items_stretch();
        if let Some(c) = sidebar.filter(|_| open) {
            b.pane = if alone { pane } else { width };
            b.edges = (edges.0, edges.1 && alone);
            let side = col().child(self.fill(c, b));
            let line = [0.0, 1.0, 0.0, 0.0];
            e = e.child(if alone {
                side.w_full()
            } else {
                side.w(width)
                    .fill(s.sidebar_bg)
                    .border_sides(line, s.sidebar_border)
            });
        }
        if let Some(c) = content.filter(|_| !(alone && open)) {
            b.pane = if open && !alone { pane - width } else { pane };
            b.edges = (edges.0 && !open, edges.1);
            if alone {
                let paint = self.clone();
                b.back = Some(Rc::new(move |app: &mut A, ev| {
                    paint.change(app, ev, n, "show-content", false);
                }));
            }
            e = e.child(self.fill(c, b).w(0.0).min_w(0.0));
            b.back = None;
        }
        (b.edges, b.pane) = (edges, pane);
        e
    }

    fn shortcuts<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) -> El {
        let groups = self.children(n, None).into_iter().map(|section| {
            let rows = self.children(section, None).into_iter().map(|item| {
                ActionRow::new(self.key(item), self.text(item, "title"))
                    .shortcut(self.string(item, "accelerator"))
            });
            let title = self.text(section, "title");
            let group = PreferencesGroup::new().rows(rows);
            if title.is_empty() {
                group
            } else {
                group.title(title)
            }
        });
        let list: Vec<_> = groups
            .map(|g: PreferencesGroup<A>| Box::new(g).build(b))
            .collect();
        col().gap(24.0).px(12.0).py(24.0).children(list)
    }

    fn dialog<A: UiApp>(&self, n: NodeId, b: &mut Build<'_, A>) {
        let paint = self.clone();
        if self.node(n).base() == "AdwAlertDialog" {
            let mut dialog = AlertDialog::new(self.text(n, "heading"), self.text(n, "body"));
            for r in &self.node(n).items {
                let has = |f: &str| r.flags.iter().any(|g| g == f);
                let style = if has("destructive") {
                    ResponseStyle::Destructive
                } else if has("suggested") {
                    ResponseStyle::Suggested
                } else {
                    ResponseStyle::Default
                };
                let id = r.id.clone().unwrap_or_default();
                dialog = dialog.response(id, strip_mnemonic(&r.text), style);
            }
            let close = Some(self.string(n, "close-response")).filter(|c| !c.is_empty());
            let dialog = dialog.on_response(move |app: &mut A, id, ev| {
                app.ui().open.retain(|o| *o != n);
                let id = if id == "close" {
                    close.clone().unwrap_or(id)
                } else {
                    id
                };
                paint.emit(app, ev, n, "response", Some(&id));
            });
            return dialog.build(b);
        }
        let size = |name: &str, default| self.num(n, name, default).max(default) as f32;
        let old = self.node(n).base() == "GtkDialog";
        let mut dialog = Dialog::new(
            self.text(n, "title"),
            UiBelow(UiChild {
                paint: self.clone(),
                node: n,
            }),
        );
        // These draw their own header bar.
        dialog.bare = self.node(n).base() != "AdwShortcutsDialog";
        let dialog = dialog.size(
            size("content-width", if old { 480.0 } else { 360.0 }),
            size("content-height", 0.0),
        );
        let dialog = dialog.on_close(move |app: &mut A, ev| {
            app.ui().open.retain(|o| *o != n);
            paint.emit(app, ev, n, "closed", None);
        });
        dialog.build(b);
    }
}

/// One object as a widget, for the library's own containers.
struct UiChild {
    paint: Painting,
    node: NodeId,
}

impl<A: UiApp> Widget<A> for UiChild {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let e = self.paint.child(self.node, Flow::Across, b);
        // A row that sets a check button stands for it: one stop with a name and a state, not
        // two.
        let row = self.paint.node(self.node).parent;
        let target = row.and_then(|row| self.paint.slot(row, "activatable-widget"));
        let check = self.paint.node(self.node).base() == "GtkCheckButton";
        if check && target == Some(self.node) {
            e.focusable(false).a11y_hidden()
        } else {
            e
        }
    }
}

/// One object in a column.
struct UiBelow(UiChild);

impl<A: UiApp> Widget<A> for UiBelow {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        self.0.paint.child(self.0.node, Flow::Down, b)
    }
}

/// One object filling the space it is given.
struct UiFill {
    paint: Painting,
    node: NodeId,
}

impl<A: UiApp> Widget<A> for UiFill {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        self.paint.fill(self.node, b)
    }
}

/// One object as a row.
struct UiRow {
    paint: Painting,
    node: NodeId,
}

impl<A: UiApp> Row<A> for UiRow {
    fn info(&self) -> RowInfo {
        let (p, n) = (&self.paint, self.node);
        RowInfo {
            key: p.key(n),
            title: p.title(n),
            subtitle: p.subtitle(n),
            visible: p.visible(n),
        }
    }

    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let (p, n) = (self.paint, self.node);
        let (key, title, subtitle) = (p.key(n), p.title(n), p.subtitle(n));
        let enabled = p.enabled(n);
        let icon = Some(p.string(n, "icon-name")).filter(|i| !i.is_empty());
        let paint = p.clone();
        macro_rules! finish {
            ($row:expr) => {{
                let mut row = $row.enabled(enabled);
                if let Some(subtitle) = subtitle {
                    row = row.subtitle(subtitle);
                }
                if let Some(icon) = icon {
                    row = row.icon(icon);
                }
                Box::new(row).build(b)
            }};
        }
        match p.node(n).base() {
            "AdwSwitchRow" => finish!(
                SwitchRow::new(key, title)
                    .active(p.flag(n, "active", false))
                    .on_toggle(move |app: &mut A, _, ev| paint.activate(app, ev, n))
            ),
            "AdwComboRow" => p.combo_row(n).build(b),
            "AdwSpinRow" => p.spin_row(n).build(b),
            "AdwEntryRow" | "AdwPasswordEntryRow" => {
                let row = EntryRow::new(key, title).text(p.string(n, "text"));
                let row = if p.node(n).base() == "AdwEntryRow" {
                    row
                } else {
                    row.secret()
                };
                let row = p
                    .children(n, None)
                    .into_iter()
                    .chain(p.children(n, Some("suffix")))
                    .fold(row, |row, node| {
                        let paint = p.clone();
                        row.suffix(UiChild { paint, node })
                    });
                let row = row
                    .error(p.has_style(n, "error"))
                    .max_length(p.num(n, "max-length", 0.0) as usize);
                let hears = |name: &str| p.node(n).signals.iter().any(|s| s.name == name);
                // Whoever listens for the text hears every keystroke, and `apply` no more.
                let row = if hears("notify::text") || hears("changed") {
                    let typing = paint.clone();
                    row.on_change(move |app: &mut A, typed, ev| {
                        if typed != typing.string(n, "text") {
                            typing.change(app, ev, n, "text", typed);
                            typing.emit(app, ev, n, "changed", None);
                        }
                    })
                } else {
                    row
                };
                let (entered, left) = (paint.clone(), paint.clone());
                let row = row
                    .on_activate(move |app: &mut A, ev| {
                        entered.emit(app, ev, n, "entry-activated", None);
                    })
                    // What a `GtkEventControllerFocus` on the row says.
                    .on_leave(move |app: &mut A, ev| left.emit(app, ev, n, "leave", None));
                finish!(row.on_apply(move |app: &mut A, typed, ev| {
                    paint.change(app, ev, n, "text", typed);
                    paint.emit(app, ev, n, "changed", None);
                    paint.emit(app, ev, n, "apply", None);
                }))
            }
            "AdwButtonRow" => {
                let row = ButtonRow::new(key, title);
                let row = if p.has_style(n, "destructive-action") {
                    row.destructive()
                } else {
                    row
                };
                let row = match Some(p.string(n, "start-icon-name")).filter(|i| !i.is_empty()) {
                    Some(icon) => row.icon(icon),
                    None => row,
                };
                finish!(row.on_activated(move |app: &mut A, ev| paint.activate(app, ev, n)))
            }
            "AdwExpanderRow" => {
                let opening = p.clone();
                let mut row = ExpanderRow::new(key, title).open(
                    p.flag(n, "expanded", false),
                    move |app: &mut A, open, ev| opening.change(app, ev, n, "expanded", open),
                );
                if let Some(node) = p.children(n, Some("prefix")).first() {
                    row = row.prefix(UiChild {
                        paint: p.clone(),
                        node: *node,
                    });
                }
                if p.flag(n, "show-enable-switch", false) {
                    let on = p.flag(n, "enable-expansion", false);
                    row = row.enable_switch(on, move |app: &mut A, on, ev| {
                        paint.change(app, ev, n, "enable-expansion", on);
                    });
                }
                for c in p.children(n, None) {
                    row = row.row(UiRow {
                        paint: p.clone(),
                        node: c,
                    });
                }
                finish!(row)
            }
            "AdwActionRow" => {
                let mut row = ActionRow::new(key, title).error(p.has_style(n, "error"));
                let widget = |node| UiChild {
                    paint: p.clone(),
                    node,
                };
                for c in p.children(n, Some("prefix")) {
                    row = row.prefix(widget(c));
                }
                for (kind, c) in &p.node(n).children {
                    if kind.as_deref() != Some("prefix") && p.visible(*c) {
                        row = row.suffix(widget(*c));
                    }
                }
                let target = p.slot(n, "activatable-widget");
                if let Some(check) = target.filter(|t| p.node(*t).base() == "GtkCheckButton") {
                    let radio = p.group(check).len() > 1;
                    row = row.sets(radio, p.flag(check, "active", false));
                }
                let action = !p.string(n, "action-name").is_empty();
                let listens = p.node(n).signals.iter().any(|s| s.name == "activated");
                let named = p.flag(n, "activatable", false);
                if target.is_some() || action || listens || named {
                    row = row.on_activated(move |app: &mut A, ev| match target {
                        Some(target) if paint.enabled(target) => {
                            // Only the target acts; a scale or entry has nothing to press.
                            paint.activate(app, ev, target);
                            paint.emit(app, ev, n, "activated", None);
                        }
                        Some(_) => {}
                        None => paint.activate(app, ev, n),
                    });
                }
                finish!(row)
            }
            // A plain row: its child, and pressing if anyone listens.
            _ => {
                let mut e = col().w_full().min_h(0.0).px(2.0).py(2.0).corners(b.corners);
                let whole = matches!(p.node(n).base(), "GtkListBoxRow" | "AdwPreferencesRow");
                let inner = if whole { p.inner(n) } else { Some(n) };
                if let Some(c) = inner {
                    e = e.child(p.child(c, Flow::Down, b));
                }
                e
            }
        }
    }

    fn nested(&self) -> Vec<RowInfo> {
        let p = &self.paint;
        if p.node(self.node).base() != "AdwExpanderRow" {
            return Vec::new();
        }
        let rows = p.children(self.node, None).into_iter();
        rows.map(|node| {
            Row::<A>::info(&UiRow {
                paint: p.clone(),
                node,
            })
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text() {
        assert_eq!(strip_mnemonic("_Save __now"), "Save _now");
        assert_eq!(strip_markup("<b>A</b> &amp; <a href=\"x\">B</a>"), "A & B");
    }

    #[test]
    fn breakpoints() {
        assert!(matches("max-width: 500sp", 480.0, 600.0, 1.0));
        assert!(!matches("max-width: 500sp", 520.0, 600.0, 1.0));
        assert!(matches("max-width: 500sp", 520.0, 600.0, 1.25));
        assert!(matches(
            "max-width: 400px or max-height: 360px",
            800.0,
            300.0,
            1.0
        ));
        assert!(!matches(
            "min-width: 400px and max-height: 360px",
            800.0,
            500.0,
            1.0
        ));
        assert!(matches("max-aspect-ratio: 3/4", 300.0, 500.0, 1.0));
        assert!(!matches("nonsense", 300.0, 500.0, 1.0));
    }

    #[test]
    fn bindings_and_templates() {
        let mut ui = Ui::parse([
            "using Gtk 4.0; using Adw 1;
             Box { $Named one { name: 'First'; } $Named two {}
               Switch sw { active: bind check.active bidirectional; }
               CheckButton check { active: true; }
               Label shout { label: bind $upper(one.name); visible: bind sw.active inverted; } }",
            "using Gtk 4.0;
             template $Named: Box { name: 'Default'; Label inner { label: bind template.name; } }",
        ])
        .unwrap()
        .closure("upper", |a| Value::String(plain(&a[0]).to_uppercase()));

        assert_eq!(ui.string("one/inner", "label"), "First");
        assert_eq!(ui.string("two/inner", "label"), "Default");
        assert_eq!(ui.string("shout", "label"), "FIRST");
        ui.set("one", "name", "Second");
        assert_eq!(ui.string("one/inner", "label"), "Second");
        assert_eq!(ui.string("two/inner", "label"), "Default");

        assert!(ui.bool("sw", "active") && !ui.bool("shout", "visible"));
        ui.set("sw", "active", false);
        assert!(
            !ui.bool("check", "active"),
            "a two-way binding changes its source"
        );
        assert!(ui.bool("shout", "visible"));
        assert!(ui.unsupported().is_empty());
    }

    #[test]
    fn loops_end() {
        let ui = Ui::parse([
            "using Gtk 4.0;
             template $A: Box { $A {} Label a { label: bind b.label; } Label b { label: bind a.label; } }",
        ])
        .unwrap();
        ui.string("a", "label");
    }

    #[test]
    fn text_from_files_is_translated_and_text_from_code_is_not() {
        let mut ui = Ui::parse(["using Gtk 4.0; Box root { Label one { label: \"Next\"; } \
                                 Label two { label: \"Next\"; } }"])
        .unwrap();
        ui.translate(|text| (text == "Next").then(|| "Weiter".to_owned()));
        ui.set("two", "label", "Next");
        let at = |name: &str| ui.find(name).unwrap();
        assert_eq!(
            ui.translation(at("one"), "label").as_deref(),
            Some("Weiter")
        );
        assert_eq!(ui.translation(at("two"), "label"), None);
    }

    #[test]
    fn rows_come_and_go() {
        let mut ui = Ui::parse(["using Gtk 4.0; ListBox list {}
             template $Item: ListBoxRow { Label title { label: bind template.name; } }"])
        .unwrap();
        for i in 0..3 {
            ui.append("list", "Item", &format!("item-{i}"));
            ui.set(&format!("item-{i}"), "name", format!("Item {i}"));
        }
        assert_eq!(ui.string("item-2/title", "label"), "Item 2");
        ui.remove("item-1");
        assert!(ui.has("item-0") && !ui.has("item-1"));
        let list = ui.find("list").unwrap();
        assert_eq!(ui.tree.nodes[list].children.len(), 2);
    }

    #[test]
    fn tables_are_sorted_and_unique() {
        for table in [SUPPORTED, INVISIBLE] {
            assert!(table.windows(2).all(|w| w[0] < w[1]));
            assert_eq!(table.iter().collect::<HashSet<_>>().len(), table.len());
        }
    }

    struct Panel {
        ui: Ui,
        heard: Vec<String>,
    }

    impl UiApp for Panel {
        fn ui(&mut self) -> &mut Ui {
            &mut self.ui
        }

        fn signal(&mut self, s: &Signal, _: &mut Event<'_>) {
            self.heard
                .push(format!("{} {} {}", s.handler, s.object, s.name));
        }
    }

    impl App for Panel {
        fn view(&self, _: &crate::ViewCx) -> Window<Self> {
            self.ui.window("Panel")
        }
    }

    #[test]
    fn signals_connected_by_code_are_heard() {
        let mut ui = Ui::parse([r#"
            using Gtk 4.0; using Adw 1;
            template $Panel: Adw.Bin { child: Button start { label: "Start"; }; }"#])
        .unwrap();
        ui.connect("start", "clicked", "on_start");
        let mut t = crate::testing::Tester::new(
            Panel {
                ui,
                heard: Vec::new(),
            },
            (400.0, 300.0),
        );
        t.click("start");
        assert_eq!(t.app().heard, ["on_start start clicked"]);
    }

    #[test]
    fn search_entries_report_every_keystroke() {
        let mut ui = Ui::parse([r#"
            using Gtk 4.0; using Adw 1;
            template $Panel: Adw.Bin { child: SearchEntry find {}; }"#])
        .unwrap();
        ui.connect("find", "search-changed", "on_search");
        let mut t = crate::testing::Tester::new(
            Panel {
                ui,
                heard: Vec::new(),
            },
            (400.0, 300.0),
        );
        t.click("find-entry");
        t.type_text("ab");
        assert_eq!(t.app().heard, ["on_search find search-changed"; 2]);
        assert_eq!(t.app().ui.string("find", "text"), "ab");
    }

    #[test]
    fn painted_objects_hear_only_presses_on_themselves() {
        let ui = Ui::parse([r#"
            using Gtk 4.0; using Adw 1;
            template $Panel: Adw.Bin { child: Box { Button start { label: "Start"; } $Map map {} }; }"#])
        .unwrap()
        .painter("Map", |_| rune::el().size(200.0, 100.0));
        let mut t = crate::testing::Tester::new(
            Panel {
                ui,
                heard: Vec::new(),
            },
            (400.0, 300.0),
        );
        t.click("start");
        assert!(t.app().heard.is_empty(), "{:?}", t.app().heard);
    }

    #[test]
    fn a_list_shows_the_rows_it_is_given_in_that_order() {
        let ui = Ui::parse([r#"
            using Gtk 4.0;
            using Adw 1;
            template $Panel: Adw.Bin { child: ListBox list {
                Button one { label: "One"; }
                Button two { label: "Two"; }
                Button three { label: "Three"; }
            }; }"#])
        .unwrap();
        let mut t = crate::testing::Tester::new(
            Panel {
                ui,
                heard: Vec::new(),
            },
            (400.0, 300.0),
        );
        t.act(|p, _| p.ui.arrange("list", ["three", "one"]));
        assert!(t.reads("One") && t.reads("Three") && !t.reads("Two"));
        let y = |t: &mut crate::testing::Tester<Panel>, id| t.runtime().find(id).expect(id).1;
        assert!(y(&mut t, "three") < y(&mut t, "one"));
        t.act(|p, _| p.ui.arrange("list", ["one", "two", "three"]));
        assert!(t.reads("Two") && y(&mut t, "one") < y(&mut t, "three"));
    }

    #[test]
    fn indicator_dots_follow_their_carousel() {
        let ui = Ui::parse([r#"
            using Gtk 4.0;
            using Adw 1;
            template $Panel: Adw.Bin { child: Box {
                Adw.CarouselIndicatorDots dots { carousel: pages; }
                Adw.Carousel pages { Label { label: "One"; } Label { label: "Two"; } }
            }; }"#])
        .unwrap();
        let mut t = crate::testing::Tester::new(
            Panel {
                ui,
                heard: Vec::new(),
            },
            (400.0, 300.0),
        );
        assert!(t.reads("One") && !t.reads("Two"));
        t.act(|p, _| p.ui.set("pages", "position", 1.0));
        assert!(t.reads("Two") && !t.reads("One"));
    }

    #[test]
    fn a_scrolled_window_is_as_tall_as_it_must_be() {
        let ui = Ui::parse([r#"
            using Gtk 4.0;
            using Adw 1;
            template $Panel: Adw.Bin { child: ScrolledWindow { Box {
                orientation: vertical;
                ScrolledWindow {
                    vexpand: true;
                    min-content-height: 200;
                    Button list { label: "List"; }
                }
                Button below { label: "Below"; }
            } }; }"#])
        .unwrap();
        let mut t = crate::testing::Tester::new(
            Panel {
                ui,
                heard: Vec::new(),
            },
            (400.0, 150.0),
        );
        let mut y = |id| t.runtime().find(id).expect(id).1;
        assert!(
            y("below") - y("list") >= 180.0,
            "{}",
            y("below") - y("list")
        );
    }

    #[test]
    fn code_opens_expander_rows_and_hears_of_it() {
        let ui = Ui::parse([r#"
            using Gtk 4.0;
            using Adw 1;
            template $Panel: Adw.Bin { child: Adw.PreferencesPage { Adw.PreferencesGroup {
                Adw.ExpanderRow more {
                    title: "More";
                    notify::expanded => $opened();
                    Adw.ActionRow inside { title: "Inside"; }
                }
            } }; }"#])
        .unwrap();
        let mut t = crate::testing::Tester::new(
            Panel {
                ui,
                heard: Vec::new(),
            },
            (400.0, 300.0),
        );
        assert!(t.runtime().find("inside").is_none());
        t.act(|app, _| app.ui.set("more", "expanded", true));
        assert!(t.runtime().find("inside").is_some());
        t.click("more");
        assert!(t.runtime().find("inside").is_none());
        assert!(!t.app().ui.bool("more", "expanded"));
        assert_eq!(t.app().heard, ["opened more notify::expanded"]);
    }

    #[test]
    fn the_first_at_the_end_of_a_header_bar_is_outermost() {
        let ui = Ui::parse([r#"
            using Gtk 4.0;
            using Adw 1;
            template $Panel: Adw.Bin { child: Adw.HeaderBar {
                show-title: false;
                [end] Button one { label: "One"; }
                [end] Button two { label: "Two"; }
            }; }"#])
        .unwrap();
        let mut t = crate::testing::Tester::new(
            Panel {
                ui,
                heard: Vec::new(),
            },
            (400.0, 300.0),
        );
        let mut x = |id| t.runtime().find(id).expect(id).0;
        assert!(x("two") < x("one"));
    }

    #[test]
    fn a_text_view_that_is_not_editable_is_text() {
        let ui = Ui::parse([r#"
            using Gtk 4.0;
            using Adw 1;
            template $Panel: Adw.Bin { child: TextView log { editable: false; monospace: true; }; }"#])
        .unwrap();
        let mut t = crate::testing::Tester::new(
            Panel {
                ui,
                heard: Vec::new(),
            },
            (400.0, 300.0),
        );
        t.act(|p, _| p.ui.set("log", "text", "step 1\nstep 2"));
        assert!(t.reads("step 1"));
    }

    #[test]
    fn a_picture_shows_its_file() {
        let file = std::env::temp_dir().join(format!("adw-picture-{}.svg", std::process::id()));
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="4">
            <rect width="8" height="4"/></svg>"#;
        std::fs::write(&file, svg).unwrap();
        assert!(crate::widgets::file_picture(&file, 32.0).is_some());
        std::fs::remove_file(&file).unwrap();
        assert!(crate::widgets::file_picture(&file, 32.0).is_none());
    }

    #[test]
    fn painted_objects_read_properties_and_hear_presses() {
        let ui = Ui::parse([r#"
            using Gtk 4.0; using Adw 1;
            template $Panel: Adw.Bin { child: Box { margin-start: 40; margin-top: 20; $Map map { place: "Lisbon"; } }; }"#])
        .unwrap()
        .painter("Map", |p| {
            rune::text(format!("Pin at {}", p.string("place"))).size(200.0, 100.0)
        });
        let mut t = crate::testing::Tester::new(
            Panel {
                ui,
                heard: Vec::new(),
            },
            (400.0, 300.0),
        );
        assert!(t.reads("Pin at Lisbon"));
        t.act(|p, _| p.ui.set("map", "place", "Oslo"));
        assert!(t.reads("Pin at Oslo"));
        let (cx, cy) = t.runtime().find("map").expect("the map");
        t.click("map");
        assert_eq!(t.app().heard, ["Map map pressed"]);
        let x = t.app().ui.number("map", "pressed-x") as f32;
        let y = t.app().ui.number("map", "pressed-y") as f32;
        assert!(
            (x - (cx - 40.0)).abs() < 1.0 && (y - (cy - 20.0)).abs() < 1.0,
            "{x} {y}"
        );
        assert_eq!(t.app().ui.number("map", "width"), 200.0);
        assert_eq!(t.app().ui.number("map", "height"), 100.0);
    }

    #[test]
    fn entries_activate_on_enter_and_not_on_blur() {
        let ui = Ui::parse([r#"
            using Gtk 4.0; using Adw 1;
            template $Panel: Adw.Bin { child: Box {
              Entry name { activate => $go(); }
              Button other { label: "Other"; clicked => $other(); }
            }; }"#])
        .unwrap();
        let mut t = crate::testing::Tester::new(
            Panel {
                ui,
                heard: Vec::new(),
            },
            (400.0, 300.0),
        );
        t.click("name-entry");
        t.type_text("Ada");
        t.click("other");
        assert_eq!(t.app().ui.string("name", "text"), "Ada");
        assert_eq!(t.app().heard, ["other other clicked"]);
        t.click("name-entry");
        t.press(rune::edit::Key::Enter);
        assert_eq!(t.app().heard, ["other other clicked", "go name activate"]);
    }

    fn panel(content: &str) -> crate::testing::Tester<Panel> {
        let file =
            format!("using Gtk 4.0; using Adw 1; template $Panel: Adw.Bin {{ child: {content}; }}");
        let ui = Ui::parse([file.as_str()]).unwrap();
        assert!(ui.unsupported().is_empty(), "{:?}", ui.unsupported());
        let heard = Vec::new();
        crate::testing::Tester::new(Panel { ui, heard }, (400.0, 600.0))
    }

    #[test]
    fn untitled_empty_groups_side_by_side_have_their_own_keys() {
        let mut t = panel(
            r#"Box {
              ListBox { styles ["boxed-list"] }
              ListBox { styles ["boxed-list"] }
              Adw.PreferencesGroup {}
              Adw.PreferencesGroup {}
            }"#,
        );
        assert_eq!(t.runtime().duplicate_keys().len(), 0);
    }

    #[test]
    fn a_screen_reader_gets_names_roles_and_states() {
        let mut t = panel(
            r#"Box {
                orientation: vertical;
                Label { label: "Pick one"; styles ["title-1"] }
                ProgressBar { accessibility { label: "Copying"; } }
                ListBox {
                  Adw.ActionRow a { title: "A"; activatable-widget: ca; [prefix] CheckButton ca { active: true; } }
                  Adw.ActionRow b { title: "B"; activatable-widget: cb; [prefix] CheckButton cb { group: ca; } }
                }
              }"#,
        );
        let rt = t.runtime();
        for (role, name) in [
            ("heading", "Pick one"),
            ("progressbar", "Copying"),
            ("radio", "A"),
            ("radio", "B"),
        ] {
            assert!(rt.find_by_role(role, name).is_ok(), "{role} {name}");
        }
        assert!(rt.find_by_role("button", "A").is_err());
    }

    #[test]
    fn entry_rows_tell_of_typing_enter_and_leaving() {
        let mut t = panel(
            r#"Adw.PreferencesPage { Adw.PreferencesGroup {
              Adw.EntryRow name {
                title: "Name"; max-length: 3;
                notify::text => $typed(); entry-activated => $go(); leave => $left();
              }
              Adw.EntryRow other { title: "Other"; }
            } }"#,
        );
        t.click("name-entry");
        t.type_text("A");
        t.press(rune::edit::Key::Enter);
        assert_eq!(
            t.app().heard,
            ["typed name notify::text", "go name entry-activated"]
        );
        t.type_text("dam");
        assert_eq!(
            t.app().ui.string("name", "text"),
            "Ada",
            "the focus stays, and three letters fit"
        );
        t.click("other-entry");
        assert_eq!(t.app().heard.last().unwrap(), "left name leave");
    }

    #[test]
    fn a_page_within_a_page_leaves_the_scrolling_to_it() {
        let mut t = panel(
            r#"Adw.PreferencesPage { Adw.PreferencesGroup { Box { orientation: vertical;
              Adw.PreferencesPage { Adw.PreferencesGroup { Adw.SwitchRow sw { title: "On"; } } }
            } } }"#,
        );
        t.click("sw");
        assert!(t.app().ui.bool("sw", "active"));
    }

    #[test]
    fn a_combo_box_with_an_entry_is_typed_in_or_picked_from() {
        let mut t = panel("ComboBox domain { has-entry: true; changed => $changed(); }");
        assert!(!t.has("domain-menu"), "there is nothing to pick yet");
        t.act(|p, _| p.ui.set_strings("domain", ["a.example", "b.example"]));
        t.click("domain-menu");
        t.click("domain-menu-b.example");
        assert_eq!(t.app().ui.string("domain", "text"), "b.example");
        assert_eq!(t.app().ui.number("domain", "active"), 1.0);
        t.click("domain-entry");
        t.type_text("x");
        assert_eq!(t.app().ui.number("domain", "active"), -1.0);
        assert_eq!(t.app().heard, ["changed domain changed"; 2]);
    }

    #[test]
    fn style_classes_come_and_go_and_can_be_the_apps_own() {
        let ui = Ui::parse(["using Gtk 4.0; Box root { Entry name {} }"]).unwrap();
        let mut ui = ui.css_class("wide", |_, e| e.min_w(300.0));
        ui.add_css_class("name", "error");
        ui.add_css_class("name", "error");
        assert!(ui.has_css_class("name", "error"));
        ui.remove_css_class("name", "error");
        assert!(!ui.has_css_class("name", "error"), "it was there once");
        assert_eq!(ui.key("name").as_deref(), Some("name"));
        assert_eq!(ui.key("nothing"), None);
    }

    #[test]
    fn an_old_dialog_shows_its_title_content_and_buttons() {
        let mut t = panel(r#"Button { label: "Back"; }"#);
        t.act(|p, _| {
            p.ui = Ui::parse([
                "using Gtk 4.0; using Adw 1; template $Panel: Adw.Bin {}",
                r#"<interface><object class="GtkDialog" id="join">
                  <property name="title">Join</property>
                  <child internal-child="content_area"><object class="GtkBox">
                    <child><object class="GtkLabel"><property name="label">Who?</property></object></child>
                  </object></child>
                  <child type="action"><object class="GtkButton" id="ok">
                    <property name="label">OK</property></object></child>
                </object></interface>"#,
            ])
            .unwrap();
            p.ui.connect("ok", "clicked", "on_ok");
            p.ui.present("join");
        });
        assert!(t.reads("Join") && t.reads("Who?"));
        t.click("ok");
        assert_eq!(t.app().heard, ["on_ok ok clicked"]);
    }

    #[test]
    fn using_it() {
        let ui = Ui::parse([r#"
            using Gtk 4.0; using Adw 1;
            template $Panel: Adw.Bin {
              child: Adw.NavigationView view {
                Adw.NavigationPage {
                  title: "First";
                  child: Adw.PreferencesPage {
                    Adw.PreferencesGroup {
                      Adw.SwitchRow sw { title: "Switch"; notify::active => $toggled(); }
                      Adw.ActionRow row {
                        title: "Other"; sensitive: bind sw.active; activatable-widget: inner;
                        Switch inner {}
                      }
                      Adw.ActionRow a { title: "A"; activatable-widget: ca; [prefix] CheckButton ca { active: true; } }
                      Adw.ActionRow b { title: "B"; activatable-widget: cb; [prefix] CheckButton cb { group: ca; } }
                      Adw.ButtonRow go { title: "Go"; action-name: "navigation.push"; action-target: "'next'"; }
                      Adw.ButtonRow ask { title: "Ask"; activated => $on_ask(); }
                    }
                  };
                }
                Adw.NavigationPage next {
                  tag: "next"; title: "Second";
                  child: Button done { label: "Done"; action-name: "win.done"; };
                }
              };
            }
            Adw.AlertDialog sure {
              heading: "Sure?";
              responses [ no: "No", yes: "_Yes" destructive ]
              response => $answered();
            }"#])
        .unwrap();
        let mut t = crate::testing::Tester::new(
            Panel {
                ui,
                heard: Vec::new(),
            },
            (700.0, 600.0),
        );

        t.click("row");
        assert!(
            !t.app().ui.bool("inner", "active"),
            "a disabled row does nothing"
        );
        t.click("sw");
        t.click("row");
        assert!(t.app().ui.bool("sw", "active") && t.app().ui.bool("inner", "active"));

        t.click("b");
        assert!(t.app().ui.bool("cb", "active") && !t.app().ui.bool("ca", "active"));
        t.click("b");
        assert!(t.app().ui.bool("cb", "active"), "one of a group stays on");

        t.act(|p, _| p.ui.present("sure"));
        assert!(t.reads("Sure?"));
        t.click("response-yes");
        assert!(!t.reads("Sure?"));

        t.click("go");
        assert!(t.has("done") && !t.has("sw"));
        t.click("done");
        t.press(rune::edit::Key::Escape);
        let heard = &t.app().heard;
        assert_eq!(
            heard,
            &[
                "toggled sw notify::active",
                "answered sure response",
                "win.done done action"
            ]
        );
    }
}
