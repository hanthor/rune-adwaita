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

pub fn matching<'a>(items: &'a [Item], search: &str, current: &str) -> Vec<&'a Item> {
    let search = search.to_lowercase();
    let words: Vec<_> = search.split_whitespace().collect();
    let text = |i: &Item| format!("{} {}", i.title, i.subtitle).to_lowercase();
    let mut found: Vec<_> = items
        .iter()
        .filter(|i| words.iter().all(|w| text(i).contains(w)))
        .collect();
    let first = words.first().copied().unwrap_or("");
    found.sort_by_key(|i| {
        (
            i.id != current,
            !i.title.to_lowercase().starts_with(first),
        )
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_must_match_and_the_current_one_leads() {
        let items = vec![
            Item::new("a", "New York").subtitle("America"),
            Item::new("b", "York"),
            Item::new("c", "Paris").subtitle("Europe"),
        ];
        let ids = |search, current| {
            matching(&items, search, current)
                .iter()
                .map(|i| i.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids("", "c")[0], "c");
        assert_eq!(ids("york", ""), ["b", "a"]);
        assert_eq!(ids("york ameri", ""), ["a"]);
    }
}
