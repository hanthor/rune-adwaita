//! A dialog to pick one of many things, with a search field.

use std::rc::Rc;

use adw::prelude::*;

use crate::Tuna;

/// More rows than anyone reads; searching finds the rest.
const SHOWN: usize = 60;

/// One thing to pick.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub subtitle: String,
}

impl Item {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: String::new(),
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = subtitle.into();
        self
    }
}

type Picked = Rc<dyn Fn(&mut Tuna, String, &mut Event<'_>)>;

/// The open picker.
pub struct Picker {
    title: String,
    items: Vec<Item>,
    current: String,
    search: String,
    picked: Picked,
}

impl Picker {
    pub fn new(
        title: impl Into<String>,
        items: Vec<Item>,
        current: impl Into<String>,
        picked: impl Fn(&mut Tuna, String, &mut Event<'_>) + 'static,
    ) -> Self {
        Self {
            title: title.into(),
            items,
            current: current.into(),
            search: String::new(),
            picked: Rc::new(picked),
        }
    }

    /// The items whose texts have every word, those starting with the first word before others.
    fn found(&self) -> Vec<&Item> {
        let search = self.search.to_lowercase();
        let words: Vec<_> = search.split_whitespace().collect();
        let text = |i: &Item| format!("{} {} {}", i.title, i.subtitle, i.id).to_lowercase();
        let mut found: Vec<_> = self
            .items
            .iter()
            .filter(|i| words.iter().all(|w| text(i).contains(w)))
            .collect();
        let first = words.first().copied().unwrap_or("");
        found.sort_by_key(|i| {
            (
                i.id != self.current,
                !i.title.to_lowercase().starts_with(first),
            )
        });
        found
    }
}

pub fn dialog(t: &Tuna) -> Option<Dialog<Tuna>> {
    let picker = t.picker.as_ref()?;
    let found = picker.found();
    let more = found.len().saturating_sub(SHOWN);
    let search = PreferencesGroup::new().row(
        EntryRow::new("picker-search", "Search")
            .autofocus()
            .text(picker.search.clone())
            .on_change(|t: &mut Tuna, text, _| {
                if let Some(picker) = &mut t.picker {
                    picker.search = text;
                }
            }),
    );
    let list = PreferencesGroup::new().description(match (found.len(), more) {
        (0, _) => "Nothing found".to_owned(),
        (_, 0) => String::new(),
        _ => format!("{more} more: search to find them"),
    });
    let list = list.rows(found.into_iter().take(SHOWN).map(|item| {
        let (id, picked) = (item.id.clone(), picker.picked.clone());
        let row = ActionRow::new(format!("pick-{id}"), item.title.clone())
            .subtitle(item.subtitle.clone());
        let row = if item.id == picker.current {
            row.suffix(Image::new("object-select-symbolic"))
        } else {
            row
        };
        row.on_activated(move |t: &mut Tuna, ev| {
            t.picker = None;
            picked(t, id.clone(), ev);
        })
    }));
    Some(
        Dialog::preferences(picker.title.clone(), [search, list])
            .size(460.0, 520.0)
            .on_close(|t: &mut Tuna, _| t.picker = None),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_all_words() {
        let items = vec![
            Item::new("a", "New York").subtitle("America"),
            Item::new("b", "York"),
            Item::new("c", "Paris").subtitle("Europe"),
        ];
        let mut p = Picker::new("", items, "c", |_, _, _| {});
        assert_eq!(p.found()[0].id, "c", "the current one is first");
        p.search = "york".into();
        let ids = |p: &Picker| p.found().iter().map(|i| i.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&p), ["b", "a"]);
        p.search = "york ameri".into();
        assert_eq!(ids(&p), ["a"]);
    }
}
