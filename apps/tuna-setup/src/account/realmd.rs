//! Enterprise logins through realmd, after GNOME Initial Setup's `um-realm-manager.c`.
//!
//! GNOME Initial Setup asks Kerberos for a ticket itself, both to check the password and to
//! join with. This hands realmd the name and password instead, which it accepts for the same
//! domains.

use std::collections::HashMap;

use gio::glib::{self, Variant, prelude::*, variant::ObjectPath};

use crate::dbus::{self, Call, Side};

const REALMD: &str = "org.freedesktop.realmd";
const ROOT: &str = "/org/freedesktop/realmd";
const REALM: &str = "org.freedesktop.realmd.Realm";
const KERBEROS: &str = "org.freedesktop.realmd.Kerberos";
const MEMBERSHIP: &str = "org.freedesktop.realmd.KerberosMembership";
/// GDBus's "no timeout": joining installs packages first where they are missing.
const NO_TIMEOUT: i32 = i32::MAX;

/// A domain this computer is in, or could join.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Realm {
    pub path: String,
    pub name: String,
    pub domain: String,
    pub configured: bool,
    pub login_format: Option<String>,
    pub administrator: String,
    /// Kinds of credentials to join with, and whose.
    pub credentials: Vec<(String, String)>,
}

/// Whose name and password a computer joins with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    User,
    Administrator,
}

impl Owner {
    fn id(self) -> &'static str {
        match self {
            Owner::User => "user",
            Owner::Administrator => "administrator",
        }
    }
}

impl Realm {
    /// Whether the domain takes this person's name and password to join.
    pub fn takes_password_of(&self, owner: Owner) -> bool {
        let taken = |(kind, whose): &(String, String)| kind == "password" && whose == owner.id();
        self.credentials.iter().any(taken)
    }

    /// The name an account of the domain has on this computer.
    pub fn login(&self, user: &str) -> Option<String> {
        let format = self.login_format.as_ref()?;
        Some(format.replacen("%U", user, 1).replacen("%D", &self.name, 1))
    }
}

#[cfg(test)]
pub fn sample(name: &str, joins_with: &[Owner]) -> Realm {
    Realm {
        path: format!("{ROOT}/{name}"),
        name: name.into(),
        domain: name.into(),
        login_format: Some("%U@%D".into()),
        credentials: joins_with
            .iter()
            .map(|o| ("password".into(), o.id().into()))
            .collect(),
        ..Realm::default()
    }
}

/// Why a computer couldn't join.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JoinError {
    /// The name or the password was wrong, or that person may not add computers.
    BadLogin(String),
    BadHostname(String),
    Other(String),
}

impl JoinError {
    pub fn message(&self) -> &str {
        match self {
            Self::BadLogin(m) | Self::BadHostname(m) | Self::Other(m) => m,
        }
    }

    fn from(mut error: glib::Error) -> Self {
        let kind = gio::DBusError::remote_error(&error);
        gio::DBusError::strip_remote_error(&mut error);
        let message = error.message().to_owned();
        match kind.as_deref() {
            Some("org.freedesktop.realmd.Error.AuthenticationFailed") => Self::BadLogin(message),
            Some("org.freedesktop.realmd.Error.BadHostname") => Self::BadHostname(message),
            _ => Self::Other(message),
        }
    }
}

/// Why no domain was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiscoverError {
    /// There is one, but of a kind that can't be joined from here.
    NoMembership,
    NotFound,
    Other(String),
}

type Interfaces = HashMap<String, HashMap<String, Variant>>;

fn realm(path: &str, interfaces: &Interfaces) -> Option<Realm> {
    let common = interfaces.get(REALM)?;
    let kerberos = interfaces.get(KERBEROS)?;
    let membership = interfaces.get(MEMBERSHIP)?;
    let string = |of: &HashMap<String, Variant>, name: &str| {
        of.get(name)
            .and_then(|v| v.get::<String>())
            .unwrap_or_default()
    };
    Some(Realm {
        path: path.to_owned(),
        name: string(common, "Name"),
        domain: string(kerberos, "DomainName"),
        configured: !string(common, "Configured").is_empty(),
        login_format: common
            .get("LoginFormats")
            .and_then(|v| v.get::<Vec<String>>())
            .and_then(|all| all.into_iter().next()),
        administrator: string(membership, "SuggestedAdministrator"),
        credentials: membership
            .get("SupportedJoinCredentials")
            .and_then(|v| v.get())
            .unwrap_or_default(),
    })
}

/// The objects of a `GetManagedObjects` reply.
fn objects(reply: &Variant) -> HashMap<String, Interfaces> {
    let found: Option<(HashMap<ObjectPath, Interfaces>,)> = reply.get();
    let (found,) = found.unwrap_or_default();
    found
        .into_iter()
        .map(|(path, interfaces)| (path.as_str().to_owned(), interfaces))
        .collect()
}

fn managed(
    cancellable: Option<&gio::Cancellable>,
) -> Result<HashMap<String, Interfaces>, glib::Error> {
    let list = Call {
        side: Side::System,
        name: REALMD,
        path: ROOT,
        interface: "org.freedesktop.DBus.ObjectManager",
        method: "GetManagedObjects",
    };
    Ok(objects(&dbus::call_within(&list, None, -1, cancellable)?))
}

/// The domains realmd knows of, or `None` without realmd.
pub fn known() -> Option<Vec<Realm>> {
    let objects = managed(None).ok()?;
    let mut realms: Vec<_> = objects.iter().filter_map(|(p, i)| realm(p, i)).collect();
    realms.sort_by(|a, b| a.path.cmp(&b.path));
    Some(realms)
}

/// Looks for the domain called `input`, or for the network's own when it is empty. The one
/// realmd prefers is first.
pub fn discover(input: &str, cancellable: &gio::Cancellable) -> Result<Vec<Realm>, DiscoverError> {
    let failed = |mut e: glib::Error| {
        gio::DBusError::strip_remote_error(&mut e);
        DiscoverError::Other(e.message().to_owned())
    };
    let ask = Call {
        side: Side::System,
        name: REALMD,
        path: ROOT,
        interface: "org.freedesktop.realmd.Provider",
        method: "Discover",
    };
    let args = (input, HashMap::<String, Variant>::new()).to_variant();
    let reply =
        dbus::call_within(&ask, Some(&args), NO_TIMEOUT, Some(cancellable)).map_err(failed)?;
    let (_, paths): (i32, Vec<ObjectPath>) = reply.get().unwrap_or_default();
    let objects = managed(Some(cancellable)).map_err(failed)?;
    pick(paths.iter().map(ObjectPath::as_str), &objects)
}

fn pick<'a>(
    paths: impl Iterator<Item = &'a str>,
    objects: &HashMap<String, Interfaces>,
) -> Result<Vec<Realm>, DiscoverError> {
    let known: Vec<_> = paths.filter_map(|p| Some((p, objects.get(p)?))).collect();
    let realms: Vec<_> = known.iter().filter_map(|(p, i)| realm(p, i)).collect();
    match (realms.is_empty(), known.is_empty()) {
        (false, _) => Ok(realms),
        (true, false) => Err(DiscoverError::NoMembership),
        (true, true) => Err(DiscoverError::NotFound),
    }
}

/// Makes this computer a member of the domain.
pub fn join(
    realm: &Realm,
    owner: Owner,
    name: &str,
    password: &str,
    cancellable: &gio::Cancellable,
) -> Result<(), JoinError> {
    let join = Call {
        side: Side::System,
        name: REALMD,
        path: &realm.path,
        interface: MEMBERSHIP,
        method: "Join",
    };
    let args = join_arguments(owner, name, password);
    dbus::call_within(&join, Some(&args), NO_TIMEOUT, Some(cancellable))
        .map(|_| ())
        .map_err(JoinError::from)
}

fn join_arguments(owner: Owner, name: &str, password: &str) -> Variant {
    let secret = (name, password).to_variant();
    // The computer stays the person's own to manage.
    let options = HashMap::from([("manage-system", false.to_variant())]);
    (("password", owner.id(), secret), options).to_variant()
}

/// Lets an account of the domain log in here.
pub fn permit(realm: &Realm, login: &str, cancellable: &gio::Cancellable) -> Result<(), String> {
    let change = Call {
        side: Side::System,
        name: REALMD,
        path: &realm.path,
        interface: REALM,
        method: "ChangeLoginPolicy",
    };
    let nobody: [&str; 0] = [];
    let options = HashMap::<String, Variant>::new();
    let args = ("", [login].as_slice(), nobody.as_slice(), options).to_variant();
    dbus::call_within(&change, Some(&args), NO_TIMEOUT, Some(cancellable))
        .map(|_| ())
        .map_err(|e| JoinError::from(e).message().to_owned())
}

/// Names this computer, before it joins under that name.
pub fn set_hostname(name: &str) -> Result<(), String> {
    let set = Call {
        side: Side::System,
        name: "org.freedesktop.hostname1",
        path: "/org/freedesktop/hostname1",
        interface: "org.freedesktop.hostname1",
        method: "SetStaticHostname",
    };
    dbus::call_within(&set, Some(&(name, true).to_variant()), NO_TIMEOUT, None)
        .map(|_| ())
        .map_err(|e| JoinError::from(e).message().to_owned())
}

#[cfg(test)]
mod tests {
    use gio::glib::VariantTy;

    use super::*;

    const REPLY: &str = "({'/r/ad': {
        'org.freedesktop.realmd.Realm': {'Name': <'ad.example.com'>, 'Configured': <''>,
            'LoginFormats': <['%U@%D', 'x']>},
        'org.freedesktop.realmd.Kerberos': {'RealmName': <'AD.EXAMPLE.COM'>,
            'DomainName': <'ad.example.com'>},
        'org.freedesktop.realmd.KerberosMembership': {'SuggestedAdministrator': <'Administrator'>,
            'SupportedJoinCredentials': <[('ccache', 'user'), ('password', 'administrator')]>}},
      '/r/ldap': {'org.freedesktop.realmd.Realm': {'Name': <'ldap.example.com'>}}},)";

    fn reply() -> HashMap<String, Interfaces> {
        let kind = VariantTy::new("(a{oa{sa{sv}}})").unwrap();
        objects(&Variant::parse(Some(kind), REPLY).unwrap())
    }

    #[test]
    fn realms_are_read_from_realmds_objects() {
        let realms = pick(["/r/ad", "/r/ldap"].into_iter(), &reply()).unwrap();
        assert_eq!(realms.len(), 1);
        let ad = &realms[0];
        assert_eq!(ad.name, "ad.example.com");
        assert_eq!(ad.administrator, "Administrator");
        assert!(!ad.configured);
        assert!(ad.takes_password_of(Owner::Administrator));
        assert!(!ad.takes_password_of(Owner::User), "only with a ticket");
        assert_eq!(ad.login("ada").as_deref(), Some("ada@ad.example.com"));
    }

    #[test]
    fn a_domain_without_kerberos_cannot_be_joined() {
        let found = |path: &'static str| pick([path].into_iter(), &reply());
        assert_eq!(found("/r/ldap"), Err(DiscoverError::NoMembership));
        assert_eq!(found("/r/gone"), Err(DiscoverError::NotFound));
    }

    #[test]
    fn joining_sends_what_realmd_expects() {
        let args = join_arguments(Owner::User, "ada", "secret");
        assert_eq!(args.type_().as_str(), "((ssv)a{sv})");
        assert_eq!(
            args.print(false),
            "(('password', 'user', <('ada', 'secret')>), {'manage-system': <false>})"
        );
    }
}
