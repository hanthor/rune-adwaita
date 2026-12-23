use rune_blueprint::{Expression, Value, parse, parse_blueprint, parse_ui};

const BLP: &str = r#"
using Gtk 4.0;
using Adw 1;

/* A comment */
template $MyPanel: Adw.NavigationPage {
  title: _("_Mouse");
  child: Adw.ToolbarView {
    [top]
    Adw.HeaderBar {}

    content: Box {
      orientation: vertical;
      spacing: 12;

      Adw.SwitchRow natural {
        title: C_("scrolling", "Natural");
        active: true;
        notify::active => $changed(template) swapped;
      }

      Adw.SpinRow {
        sensitive: bind natural.active inverted;
        visible: bind $is_visible(template.narrow) as <bool>;
        adjustment: Adjustment { lower: -1.5; upper: 10; };
        styles ["card", "dimmed"]
      }

      Scale {
        marks [ mark (-1, bottom, _("Slow")), mark (0), ]
      }

      $Custom {}
    };
  };
}

menu primary {
  section {
    item { label: _("Help"); action: "app.help"; }
    item (_("Quit"), "app.quit")
  }
}

Adw.AlertDialog ask {
  heading: 'Really\?';
  responses [ cancel: _("Cancel"), go: _("Go") destructive disabled, ]
}
"#;

#[test]
fn blueprint() {
    let doc = parse(BLP).unwrap();
    let panel = &doc.objects[0];
    assert_eq!(panel.class, "MyPanel");
    assert_eq!(panel.template_parent.as_deref(), Some("AdwNavigationPage"));
    assert_eq!(
        panel.property("title"),
        Some(&Value::String("_Mouse".into()))
    );

    let mut classes = Vec::new();
    panel.walk(&mut |o| classes.push(o.class.clone()));
    assert!(classes.contains(&"AdwHeaderBar".to_owned()));
    assert!(classes.contains(&"Custom".to_owned()));

    let mut found = 0;
    panel.walk(&mut |o| match o.class.as_str() {
        "AdwSwitchRow" => {
            assert_eq!(o.id.as_deref(), Some("natural"));
            assert_eq!(o.signals[0].name, "notify::active");
            assert_eq!(o.signals[0].handler, "changed");
            found += 1;
        }
        "AdwSpinRow" => {
            assert!(matches!(o.property("sensitive"), Some(Value::Bind(
                Expression::Property { object, inverted: true, .. })) if object == "natural"));
            assert!(matches!(o.property("visible"), Some(Value::Bind(
                Expression::Closure { name, arguments })) if name == "is_visible" && arguments.len() == 1));
            assert_eq!(o.styles, ["card", "dimmed"]);
            found += 1;
        }
        "GtkAdjustment" => {
            assert_eq!(o.property("lower"), Some(&Value::Number(-1.5)));
            found += 1;
        }
        "GtkScale" => {
            assert_eq!(o.marks[0].label.as_deref(), Some("Slow"));
            assert_eq!(o.marks.len(), 2);
            found += 1;
        }
        _ => {}
    });
    assert_eq!(found, 4);

    let menu = &doc.objects[1];
    assert_eq!(menu.children[0].object.children.len(), 2);
    let ask = &doc.objects[2];
    assert_eq!(
        ask.property("heading"),
        Some(&Value::String("Really?".into()))
    );
    assert_eq!(ask.items[1].flags, ["destructive", "disabled"]);
}

#[test]
fn ui_xml_gives_the_same_tree() {
    let blp = parse_blueprint(
        r#"using Gtk 4.0; using Adw 1;
        Adw.ActionRow row {
          title: _("Name"); sensitive: bind sw.active; width-request: 40;
          activated => $go();
          [suffix] Switch sw { valign: center; styles ["x"] }
        }"#,
    );
    let ui = parse_ui(
        r#"<?xml version="1.0"?><interface>
        <requires lib="gtk" version="4.0"/>
        <object class="AdwActionRow" id="row">
          <property name="title" translatable="yes">Name</property>
          <property name="sensitive" bind-source="sw" bind-property="active"/>
          <property name="width_request">40</property>
          <signal name="activated" handler="go"/>
          <child type="suffix">
            <object class="GtkSwitch" id="sw">
              <property name="valign">3</property>
              <style><class name="x"/></style>
            </object>
          </child>
        </object></interface>"#,
    );
    assert_eq!(blp.unwrap(), ui.unwrap());
}

#[test]
fn errors_say_where() {
    let e = parse("using Gtk 4.0;\nBox {\n  spacing 3;\n}").unwrap_err();
    assert_eq!((e.line, e.column), (3, 3));
    assert!(parse("Box { label: \"x").is_err());
    assert!(parse("Box {").is_err());
    assert!(parse("<interface><object/></interface>").is_err());
    assert!(parse(&"Box { ".repeat(100_000)).is_err());
}

/// Reads every interface file under `$BLUEPRINT_CORPUS`, e.g. a checkout of GNOME Settings.
#[test]
fn corpus() {
    let Some(root) = std::env::var_os("BLUEPRINT_CORPUS") else {
        return;
    };
    let (mut read, mut failed) = (0, Vec::new());
    let mut dirs: Vec<std::path::PathBuf> = std::env::split_paths(&root).collect();
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "blp" || e == "ui") {
                read += 1;
                if let Err(e) = parse(&std::fs::read_to_string(&path).unwrap()) {
                    failed.push(format!("{}:{e}", path.display()));
                }
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{} of {read} failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
    println!("read {read} files");
}

/// Compares each `.blp` under `$BLUEPRINT_CORPUS` with what the official compiler makes of it,
/// at the same path under `$BLUEPRINT_COMPILED`.
#[test]
fn same_as_the_official_compiler() {
    let var = |name| std::env::var_os(name).map(std::path::PathBuf::from);
    let (Some(root), Some(compiled)) = (var("BLUEPRINT_CORPUS"), var("BLUEPRINT_COMPILED")) else {
        return;
    };
    let (mut same, mut different) = (0, Vec::new());
    let mut dirs = vec![compiled.clone()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "ui") {
                let source = root.join(path.strip_prefix(&compiled).unwrap());
                let source = source.with_extension("blp");
                let read = |p: &std::path::Path| {
                    let mut lines = Vec::new();
                    for o in &parse(&std::fs::read_to_string(p).unwrap()).unwrap().objects {
                        flatten(o, "", &o.class, &mut lines);
                    }
                    lines
                };
                let (ours, theirs) = (read(&source), read(&path));
                let equal = |(a, b): (&String, &String)| {
                    let value = |s: &str| {
                        s.split_once(" = ")
                            .map(|(k, v)| (k.to_owned(), v.to_owned()))
                    };
                    // Enums and flags of properties whose type the parser doesn't know.
                    let number = |(k, a): (String, String), (l, b): (String, String)| {
                        k == l && a.starts_with("ident ") && b.parse::<f64>().is_ok()
                    };
                    a == b || value(a).zip(value(b)).is_some_and(|(a, b)| number(a, b))
                };
                let wrong = ours.iter().zip(&theirs).find(|p| !equal(*p));
                match wrong {
                    None if ours.len() == theirs.len() => same += 1,
                    _ => different.push(format!("{}: {wrong:?}", source.display())),
                }
            }
        }
    }
    println!("{same} files give the same tree");
    assert!(
        different.is_empty(),
        "{} differ:\n{}",
        different.len(),
        different.join("\n")
    );
}

/// One line per fact, without what the two formats can't agree on: XML has no types, so text
/// that looks like a word or a number can't be told from one.
fn flatten(o: &rune_blueprint::Object, at: &str, template: &str, out: &mut Vec<String>) {
    let at = format!("{at}/{}#{}", o.class, o.id.as_deref().unwrap_or(""));
    out.push(at.clone());
    for (name, value) in &o.properties {
        if let Value::Object(inner) = value {
            flatten(inner, &format!("{at}.{name}"), template, out);
        } else {
            out.push(format!("{at}.{name} = {}", show(value, template)));
        }
    }
    for s in &o.signals {
        out.push(format!("{at} {} => {}", s.name, s.handler));
    }
    for (n, v) in &o.layout {
        out.push(format!("{at} layout {n} = {}", show(v, template)));
    }
    for (object, name, value) in &o.setters {
        let object = if object == template {
            "template"
        } else {
            object
        };
        out.push(format!(
            "{at} sets {object}.{name} = {}",
            show(value, template)
        ));
    }
    let items = o
        .items
        .iter()
        .map(|i| format!("{:?} {} {:?}", i.id, i.text, i.flags));
    let marks = o.marks.iter().map(|m| format!("{} {:?}", m.value, m.label));
    out.extend(
        o.styles
            .iter()
            .cloned()
            .chain(items)
            .chain(marks)
            .chain(o.condition.clone()),
    );
    for c in &o.children {
        flatten(
            &c.object,
            &format!("{at}[{}]", c.kind.as_deref().unwrap_or("")),
            template,
            out,
        );
    }
}

fn show(value: &Value, template: &str) -> String {
    match value {
        Value::Ident(s) if s == "template" || s == template => "ident template".into(),
        Value::Ident(s) => format!("ident {}", s.replace('_', "-")),
        Value::String(s) => match s.parse::<f64>() {
            Ok(n) => n.to_string(),
            _ if !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) =>
            {
                format!("ident {}", s.replace('_', "-"))
            }
            _ => s.clone(),
        },
        Value::Number(n) => n.to_string(),
        Value::List(l) => l
            .iter()
            .map(|v| show(v, template))
            .collect::<Vec<_>>()
            .join(", "),
        Value::Bind(e) => express(e, template),
        // Both clear an object property.
        Value::Null => String::new(),
        other => format!("{other:?}"),
    }
}

fn express(e: &Expression, template: &str) -> String {
    match e {
        Expression::Property {
            object,
            path,
            inverted,
            bidirectional,
        } => {
            let object = if object == template {
                "template"
            } else {
                object
            };
            format!("{object}.{} {inverted} {bidirectional}", path.join("."))
        }
        Expression::Closure { name, arguments } => {
            let all: Vec<_> = arguments.iter().map(|a| express(a, template)).collect();
            format!("{name}({})", all.join(", "))
        }
        Expression::Literal(v) => show(v, template),
    }
}
