//! What KeePassXC reads in the databases this app writes, and the other way around.
//!
//! `tests/data/*.kdbx` were made by KeePassXC 2.7.6 from `keepassxc.xml`, with the password
//! "secret". Tests that run KeePassXC itself pass over it when `keepassxc-cli` isn't installed,
//! unless `NEED_KEEPASSXC` is set.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use tuna_passwords::file::SaveError;
use tuna_passwords::vault::{Field, OpenError, Scope, Vault, otp_works, web_address};

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

/// A copy of a database in `tests/data`, to change.
fn copy(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::copy(data(name), &path).unwrap();
    path
}

fn keepassxc(args: &[&str], path: &Path, password: &str) -> Option<String> {
    let child = Command::new("keepassxc-cli")
        .args(args)
        .arg(path)
        .env("QT_QPA_PLATFORM", "offscreen")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else {
        assert!(
            std::env::var_os("NEED_KEEPASSXC").is_none(),
            "keepassxc-cli isn’t installed"
        );
        eprintln!("keepassxc-cli isn’t installed: not checked with it");
        return None;
    };
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin, "{password}").unwrap();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "KeePassXC says: {errors}");
    Some(String::from_utf8(out.stdout).unwrap())
}

/// Everything KeePassXC finds in a database, a line for each thing. When it writes the custom data
/// of a file it adds the time it did, which isn't in the file.
fn everything(path: &Path, password: &str) -> Option<Vec<String>> {
    let xml = keepassxc(&["export", "-q", "-f", "xml"], path, password)?;
    let items = xml
        .split("<Item>")
        .map(|item| match item.split_once("</Item>") {
            Some((own, after)) if own.contains("_LAST_MODIFIED") => after,
            _ => item,
        });
    let lines = items
        .flat_map(str::lines)
        .map(|line| line.trim_start_matches('\t'));
    Some(lines.filter(|l| !l.is_empty()).map(str::to_owned).collect())
}

fn assert_same(before: &Option<Vec<String>>, after: &Option<Vec<String>>) {
    let (Some(before), Some(after)) = (before, after) else {
        return;
    };
    for (line, (a, b)) in before.iter().zip(after).enumerate() {
        assert_eq!(a, b, "line {line} differs");
    }
    assert_eq!(before.len(), after.len());
}

#[test]
fn nothing_is_lost_between_keepassxc_and_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = copy(dir.path(), "keepassxc.kdbx");
    let before = everything(&path, "secret");
    let bytes = std::fs::read(&path).unwrap();
    let vault = Vault::open(&path, "secret", None).unwrap();
    vault.job(false).run().unwrap();
    assert_ne!(std::fs::read(&path).unwrap(), bytes);
    assert_same(&before, &everything(&path, "secret"));
    if let Some(all) = before {
        let all = all.join("\n");
        for kept in [
            "KeePassXC-Browser Settings",
            "pubkey",
            "cmd://x",
            "Fire*",
            "oldpass",
        ] {
            assert!(all.contains(kept), "the test data lost {kept}");
        }
    }
}

#[test]
fn a_change_reaches_keepassxc_and_keeps_the_old_version() {
    let dir = tempfile::tempdir().unwrap();
    let path = copy(dir.path(), "keepassxc.kdbx");
    let mut vault = Vault::open(&path, "secret", None).unwrap();
    let id = vault.list(Scope::All, "mail")[0].id;
    let mut draft = vault.draft(id).unwrap();
    assert_eq!(draft.password, "p<ä  \"'ss ");
    assert_eq!(draft.files, ["a.txt", "b.bin"]);
    draft.password = "new & <better>\t".into();
    draft.notes = "one\ntwo  ".into();
    draft.fields.retain(|f| f.name != "Plain");
    draft.fields.push(Field {
        name: "Code word".into(),
        value: "sesame".into(),
        protected: true,
    });
    draft.files.retain(|f| f != "a.txt");
    draft.new_files.push(("c.txt".into(), b"new file".to_vec()));
    vault.apply(draft).unwrap();
    vault.job(false).run().unwrap();

    let again = Vault::open(&path, "secret", None).unwrap();
    let now = again.draft(id).unwrap();
    assert_eq!(now.files, ["b.bin", "c.txt"]);
    assert_eq!(again.attachment(id, "c.txt").unwrap(), b"new file");
    assert!(!now.fields.iter().any(|f| f.name == "Plain"));
    let versions = again.versions(id);
    assert_eq!(versions.len(), 2);
    let old = again.version(id, versions[0].index).unwrap();
    assert_eq!(old.password, "p<ä  \"'ss ");
    assert!(old.fields.iter().any(|f| f.name == "Plain"));

    let Some(shown) = keepassxc(&["export", "-q"], &path, "secret") else {
        return;
    };
    for text in [
        "new &amp; &lt;better&gt;",
        "one\ntwo  <",
        "sesame",
        "Code word",
        "c.txt",
    ] {
        assert!(shown.contains(text), "KeePassXC doesn’t find {text:?}");
    }
    // The passkey and what the browser add-on knows aren't shown here, and have to stay.
    assert!(shown.contains("KPEX_PASSKEY_CREDENTIAL_ID"));
    assert!(shown.contains("KeePassXC-Browser Settings"));
}

#[test]
fn keepassxc_opens_a_database_made_here_with_a_key_file() {
    let dir = tempfile::tempdir().unwrap();
    let (path, key) = (dir.path().join("new.kdbx"), dir.path().join("k.key"));
    std::fs::write(&key, "not a secret, but a key").unwrap();
    let mut vault = Vault::create(&path, "New & shiny", "pässword", Some(&key)).unwrap();
    let group = vault.add_group(vault.root(), "Web").unwrap();
    let mut draft = vault.blank(group);
    draft.title = "Site".into();
    draft.password = "hunter2".into();
    draft.otp = "jbsw y3dp ehpk 3pxp".into();
    let id = vault.apply(draft).unwrap();
    assert!(vault.versions(id).is_empty());
    vault.job(false).run().unwrap();
    let wrong = Vault::open(&path, "pässword", None).err();
    assert_eq!(wrong, Some(OpenError::WrongKey));
    let key = key.to_str().unwrap();
    if let Some(info) = keepassxc(&["db-info", "-q", "-k", key], &path, "pässword") {
        assert!(info.contains("New & shiny"), "{info}");
        assert!(info.contains("Argon2d"), "{info}");
        let found = keepassxc(&["export", "-q", "-k", key], &path, "pässword").unwrap();
        assert!(found.contains("hunter2") && found.contains("secret=JBSWY3DPEHPK3PXP"));
    }
}

#[test]
fn the_old_format_is_read_and_saved_only_once_converted() {
    let dir = tempfile::tempdir().unwrap();
    let path = copy(dir.path(), "old-format.kdbx");
    let before = everything(&path, "secret");
    let mut vault = Vault::open(&path, "secret", None).unwrap();
    assert!(vault.read_only());
    assert!(matches!(vault.job(false).run(), Err(SaveError::Failed(_))));
    vault.convert();
    assert!(!vault.read_only());
    vault.job(false).run().unwrap();
    // The formats write times and files differently.
    let same = |all: Option<Vec<String>>| {
        let differs = |line: &str| {
            line.contains("Time>") || line.contains("Changed>") || line.contains("Binar")
        };
        all.map(|all| all.into_iter().filter(|l| !differs(l)).collect())
    };
    assert_same(&same(before), &same(everything(&path, "secret")));
    let again = Vault::open(&path, "secret", None).unwrap();
    let mail = again.list(Scope::All, "mail")[0].id;
    assert_eq!(again.attachment(mail, "a.txt").unwrap(), b"hello");
    let times = ("2024-03-01 10:00".into(), Some("2030-01-01 00:00".into()));
    assert_eq!(again.times(mail), Some(times));
}

#[test]
fn what_another_program_saved_is_not_written_over() {
    let dir = tempfile::tempdir().unwrap();
    let path = copy(dir.path(), "keepassxc.kdbx");
    let vault = Vault::open(&path, "secret", None).unwrap();
    std::fs::write(&path, "someone else’s").unwrap();
    assert_eq!(vault.job(false).run(), Err(SaveError::Changed));
    assert_eq!(std::fs::read(&path).unwrap(), "someone else’s".as_bytes());
    vault.job(true).run().unwrap();
    vault.job(false).run().unwrap();
    // Nothing of the writing stays behind.
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_file_that_cant_be_written_stays_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let path = copy(dir.path(), "keepassxc.kdbx");
    let mut vault = Vault::open(&path, "secret", None).unwrap();
    vault.path = dir.path().join("gone/away.kdbx");
    assert!(matches!(vault.job(false).run(), Err(SaveError::Failed(_))));
    assert!(Vault::open(&path, "secret", None).is_ok());
}

#[test]
fn only_a_keepass_database_with_the_right_password_opens() {
    let open = |name: &str, password: &str| Vault::open(&data(name), password, None).err();
    assert_eq!(open("keepassxc.kdbx", "Secret"), Some(OpenError::WrongKey));
    assert_eq!(open("old-format.kdbx", ""), Some(OpenError::WrongKey));
    assert!(matches!(
        open("keepassxc.xml", "x"),
        Some(OpenError::NotADatabase(_))
    ));
    assert!(matches!(
        open("none.kdbx", "x"),
        Some(OpenError::Unreadable(_))
    ));
}

#[test]
fn the_list_searches_what_is_not_secret_and_leaves_the_bin_out() {
    let vault = Vault::open(&data("keepassxc.kdbx"), "secret", None).unwrap();
    let titles = |search: &str| {
        let list = vault.list(Scope::All, search);
        list.into_iter().map(|s| s.title).collect::<Vec<_>>()
    };
    assert_eq!(titles(""), ["Bank", "Mail & Co"]);
    assert_eq!(titles("WORK mail.example"), ["Mail & Co"]);
    assert!(titles("123456").is_empty());
    let folders = vault.folders();
    let names: Vec<_> = folders.iter().map(|f| (&*f.name, f.level, f.bin)).collect();
    assert_eq!(
        names,
        [
            ("Work", 0, false),
            ("Deep", 1, false),
            ("Recycle Bin", 0, true)
        ]
    );
    let bin = vault.list(Scope::Group(folders[2].id), "");
    assert_eq!(bin[0].title, "Deleted");
}

#[test]
fn a_reference_shows_what_it_refers_to_and_stays_a_reference() {
    let mut vault = Vault::open(&data("keepassxc.kdbx"), "secret", None).unwrap();
    let bank = vault.list(Scope::All, "bank")[0].clone();
    assert_eq!(bank.username, "me@example.org");
    let mut draft = vault.draft(bank.id).unwrap();
    assert!(draft.username.starts_with("{REF:U@I:"));
    draft.url = "{REF:A@T:mail & co} {REF:P@I:nothing} {".into();
    vault.apply(draft).unwrap();
    let shown = vault.shown(bank.id).unwrap();
    assert_eq!(
        shown.url,
        "https://mail.example.org/a?b=1&c=2 {REF:P@I:nothing} {"
    );
    // One that refers to itself ends.
    let mut draft = vault.draft(bank.id).unwrap();
    draft.title = "{REF:T@I:".to_owned() + &bank.id.to_string().replace('-', "") + "}";
    vault.apply(draft).unwrap();
    assert!(vault.shown(bank.id).unwrap().title.starts_with("{REF:"));
}

#[test]
fn deleting_goes_through_the_recycle_bin() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new.kdbx");
    let mut vault = Vault::create(&path, "New", "x", None).unwrap();
    let group = vault.add_group(vault.root(), "Web").unwrap();
    let mut draft = vault.blank(group);
    draft.title = "Site".into();
    let id = vault.apply(draft).unwrap();
    assert!(!vault.deletes_for_good(group));
    vault.delete(id);
    assert!(vault.list(Scope::All, "").is_empty());
    vault.restore(id);
    assert_eq!(vault.draft(id).unwrap().group, group);
    vault.delete_group(group);
    assert!(vault.in_bin(group));
    assert!(vault.list(Scope::All, "").is_empty());
    vault.empty_bin();
    assert!(vault.draft(id).is_none() && vault.group_name(group).is_none());
    vault.job(false).run().unwrap();
    if let Some(all) = keepassxc(&["export", "-q"], &path, "x") {
        assert_eq!(all.matches("<DeletedObject>").count(), 2);
        assert!(all.contains("Recycle Bin") && !all.contains("Site"));
    }
}

#[test]
fn one_time_codes_of_every_kind_are_read() {
    let mut vault = Vault::open(&data("keepassxc.kdbx"), "secret", None).unwrap();
    let id = vault.list(Scope::All, "mail")[0].id;
    // From RFC 6238, with the last 6 of its 8 digits.
    let secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
    for otp in [
        secret.to_owned(),
        "gezd gnbv gy3t qojq gezd gnbv gy3t qojq".into(),
        format!("otpauth://totp/a:b?secret={secret}"),
        format!("otpauth://totp/a:b?secret={secret}&algorithm=SHA1&digits=6"),
    ] {
        let mut draft = vault.draft(id).unwrap();
        draft.otp.clear();
        vault.apply(draft.clone()).unwrap();
        assert!(vault.otp(id).is_none());
        draft.otp = otp.clone();
        vault.apply(draft).unwrap();
        let code = vault.otp(id).unwrap().unwrap().value_at(59);
        assert_eq!(code.code, "287082", "{otp}");
    }
    assert!(otp_works("") && otp_works(secret) && !otp_works("not base 32!"));
    assert!(!otp_works(&format!(
        "otpauth://totp/a?secret={secret}&period=0"
    )));
}

#[test]
fn only_addresses_of_the_web_are_opened() {
    assert_eq!(web_address("example.org").unwrap(), "https://example.org/");
    assert_eq!(
        web_address("http://localhost:8080/a").unwrap(),
        "http://localhost:8080/a"
    );
    for not in [
        "",
        "bank",
        "file:///etc/passwd",
        "cmd://rm",
        "javascript:1",
        "two words.org",
    ] {
        assert_eq!(web_address(not), None, "{not}");
    }
}
