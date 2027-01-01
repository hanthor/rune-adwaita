//! Using the app as a person would, without a window.

use std::path::{Path, PathBuf};
use std::time::Duration;

use adw::rune::edit::Key;
use adw::testing::Tester;

use crate::app::{Ask, Passwords, Place};
use crate::store::Store;
use crate::vault::{Scope, Vault};

const SIZE: (f32, f32) = (1000.0, 1400.0);

/// The app, asking for the password "secret" of a copy of a database KeePassXC made.
fn locked(dir: &Path) -> (Tester<Passwords>, PathBuf) {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/keepassxc.kdbx");
    let path = dir.join("Mine.kdbx");
    std::fs::copy(data, &path).unwrap();
    let mut app = Passwords::new(Store::default(), None);
    app.start_with(path.clone());
    (Tester::new(app, SIZE), path)
}

fn unlocked(dir: &Path) -> (Tester<Passwords>, PathBuf) {
    let (mut app, path) = locked(dir);
    app.click("password-entry");
    app.type_text("secret");
    app.press(Key::Enter);
    assert!(app.app().vault.is_some());
    (app, path)
}

fn title_of(app: &Tester<Passwords>, search: &str) -> String {
    let vault = app.app().vault.as_ref().unwrap();
    format!("entry-{}", vault.list(Scope::All, search)[0].id)
}

fn titles(path: &Path) -> Vec<String> {
    let vault = Vault::open(path, "secret", None).unwrap();
    let list = vault.list(Scope::All, "");
    list.into_iter().map(|s| s.title).collect()
}

#[test]
fn a_wrong_password_can_be_tried_again_and_none_is_left_behind() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = locked(dir.path());
    app.type_text("wrong");
    app.click("unlock");
    assert!(app.reads("The password or key file is wrong"));
    assert!(app.app().unlock.password.is_empty());
    // The keyboard is in the field again, and the field is empty.
    app.type_text("secret");
    app.press(Key::Enter);
    assert!(app.reads("Mail & Co") && app.reads("Bank"));
    assert!(!app.reads("Deleted"));
    app.click("lock");
    assert!(app.app().vault.is_none() && !app.reads("Bank"));
    app.click("unlock");
    assert!(
        app.app().vault.is_none(),
        "the old password was still there"
    );
}

#[test]
fn a_password_is_only_shown_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = unlocked(dir.path());
    let bank = title_of(&app, "bank");
    app.click(&bank);
    assert!(app.reads("me@example.org") && !app.reads("123456"));
    app.click("reveal-entry-password");
    assert!(app.reads("123456"));
    app.press(Key::Escape);
    app.click(&bank);
    assert!(!app.reads("123456"));
}

#[test]
fn searching_and_browsing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = unlocked(dir.path());
    app.command('f');
    app.type_text("mail");
    assert!(app.reads("Mail & Co") && !app.reads("Bank"));
    let work = app.app().vault.as_ref().unwrap().folders()[0].id;
    app.click(&format!("nav-{work}"));
    assert!(app.reads("Bank") && !app.reads("Mail & Co"));
    assert!(app.app().search.is_empty());
}

#[test]
fn an_edit_is_saved_to_the_file_and_an_unsaved_one_asks() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = unlocked(dir.path());
    let bank = title_of(&app, "bank");
    app.click(&bank);
    app.command('e');
    app.click("title-entry");
    app.press(Key::End);
    app.type_text("ing");
    app.press(Key::Escape);
    app.press(Key::Escape);
    assert!(matches!(app.app().ask, Some(Ask::Discard(_))));
    app.click("response-close");
    app.click("save");
    assert!(matches!(app.app().place, Place::Entry(_)));
    assert!(!app.app().saving());
    assert_eq!(titles(&path), ["Banking", "Mail & Co"]);
}

#[test]
fn a_new_entry_gets_a_password_and_needs_a_title() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = unlocked(dir.path());
    app.command('n');
    app.command('s');
    assert!(app.reads("The entry needs a title"));
    app.press(Key::Tab);
    app.command('s');
    app.type_text("Alpha");
    app.command('s');
    assert_eq!(titles(&path), ["Alpha", "Bank", "Mail & Co"]);
    let vault = Vault::open(&path, "secret", None).unwrap();
    let id = vault.list(Scope::All, "alpha")[0].id;
    assert_eq!(vault.draft(id).unwrap().password.chars().count(), 20);
}

#[test]
fn a_narrow_window_shows_what_is_asked_for() {
    let mut app = Passwords::new(Store::default(), None);
    app.vault = Some(Vault::unsaved(Path::new("/nowhere/a.kdbx"), "A"));
    let mut app = Tester::new(app, (360.0, 700.0));
    assert!(app.has("nav-all") && !app.has("search-entry"));
    app.command('n');
    assert!(app.has("title-entry") && app.has("cancel") && !app.has("back"));
    app.click("cancel");
    assert!(app.has("search-entry"));
    app.click("back");
    app.command('f');
    assert!(app.has("search-entry"));
}

#[test]
fn notes_have_lines() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = unlocked(dir.path());
    let bank = title_of(&app, "bank");
    app.click(&bank);
    app.click("edit");
    app.click("notes-entry");
    app.type_text("one");
    app.press(Key::Enter);
    app.type_text("two");
    app.click("save");
    let vault = Vault::open(&path, "secret", None).unwrap();
    let id = vault.list(Scope::All, "bank")[0].id;
    assert_eq!(vault.draft(id).unwrap().notes, "one\ntwo");
}

#[test]
fn deleting_asks_and_can_be_undone() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = unlocked(dir.path());
    let bank = title_of(&app, "bank");
    app.click(&bank);
    app.click("delete");
    app.click("response-yes");
    assert_eq!(titles(&path), ["Mail & Co"]);
    let bin = app.app().vault.as_ref().unwrap().folders().pop().unwrap();
    app.click(&format!("nav-{}", bin.id));
    app.click(&bank);
    app.click("restore");
    assert_eq!(titles(&path), ["Bank", "Mail & Co"]);
}

#[test]
fn a_file_changed_elsewhere_asks_what_to_keep() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = unlocked(dir.path());
    let mut other = Vault::open(&path, "secret", None).unwrap();
    let mut draft = other.blank(other.root());
    draft.title = "From elsewhere".into();
    other.apply(draft);
    other.job(false).run().unwrap();
    let theirs = ["Bank", "From elsewhere", "Mail & Co"];

    app.command('n');
    app.type_text("Mine");
    app.click("save");
    assert!(matches!(app.app().ask, Some(Ask::Changed(_))));
    app.press(Key::Escape);
    assert!(app.app().ask.is_some(), "there has to be an answer");
    assert_eq!(titles(&path), theirs);
    app.click("response-theirs");
    assert!(app.app().ask.is_none());
    assert!(app.reads("From elsewhere") && !app.reads("Mine"));

    // And what follows is saved again.
    app.command('n');
    app.type_text("Zebra");
    app.click("save");
    assert_eq!(titles(&path).last().unwrap(), "Zebra");
}

#[test]
fn what_cant_be_written_is_asked_about_even_when_locked() {
    let dir = tempfile::tempdir().unwrap();
    let inner = dir.path().join("inner");
    std::fs::create_dir(&inner).unwrap();
    let (mut app, _) = unlocked(&inner);
    std::fs::remove_dir_all(&inner).unwrap();
    app.command('n');
    app.type_text("Mine");
    app.click("save");
    assert!(matches!(app.app().ask, Some(Ask::Failed(..))));
    app.act(|app, ev| app.lock(ev));
    assert!(matches!(app.app().ask, Some(Ask::Failed(..))));
    std::fs::create_dir(&inner).unwrap();
    app.click("response-again");
    assert!(app.app().ask.is_none());
    assert_eq!(titles(&inner.join("Mine.kdbx")).len(), 3);
}

#[test]
fn it_locks_when_not_used_but_not_over_an_edit() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = unlocked(dir.path());
    app.app().unused_for(Duration::from_secs(9 * 60));
    app.act(|app, ev| app.tick(ev));
    assert!(app.app().vault.is_some());
    app.command('n');
    app.type_text("x");
    app.app().unused_for(Duration::from_secs(11 * 60));
    app.act(|app, ev| app.tick(ev));
    assert!(app.app().vault.is_some());
    app.press(Key::Escape);
    app.press(Key::Escape);
    app.click("response-yes");
    app.app().unused_for(Duration::from_secs(11 * 60));
    app.act(|app, ev| app.tick(ev));
    assert!(app.app().vault.is_none());
}

#[test]
fn changing_the_password_needs_the_current_one() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = unlocked(dir.path());
    app.act(|app, _| app.over = Some(crate::app::Over::NewKey(Default::default())));
    let fill = |app: &mut Tester<Passwords>, field: &str, text: &str| {
        app.click(&format!("{field}-entry"));
        app.type_text(text);
    };
    fill(&mut app, "key-password", "new");
    fill(&mut app, "key-again", "new");
    app.click("key-done");
    assert!(app.reads("The current password is wrong"));
    fill(&mut app, "key-current", "secret");
    app.click("key-done");
    assert!(app.app().over.is_none());
    assert!(Vault::open(&path, "new", None).is_ok());
    assert!(Vault::open(&path, "secret", None).is_err());
}

#[test]
fn a_big_database_lists_part_of_it() {
    let mut app = Passwords::new(Store::default(), None);
    let mut vault = Vault::unsaved(Path::new("/nowhere/big.kdbx"), "Big");
    for n in 0..5000 {
        let mut draft = vault.blank(vault.root());
        draft.title = format!("Entry {n:04}");
        vault.apply(draft);
    }
    app.vault = Some(vault);
    let mut app = Tester::new(app, SIZE);
    assert!(app.has("more"));
    let start = std::time::Instant::now();
    app.act(|app, _| app.search = "entry 4999".into());
    eprintln!("searching 5000 entries: {:?}", start.elapsed());
    assert!(app.reads("Entry 4999") && !app.has("more"));
}
