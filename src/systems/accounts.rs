//! `systems.accounts`: `Accounts`, `Account`, `AccountCache`, the four account types and
//! `accounts.nbt`. Signing in is not possible: Horizon sets the player's account once, at the start
//! (`auth::set_current`), and gives a mod no web request with a body or a header, which the
//! Microsoft, Altening and session logins need.
use crate::nbt::{Compound, Tag};
use std::cell::RefCell;
use std::rc::Rc;

crate::meteor_enum!(pub enum AccountType {
    Cracked => "Cracked",
    Microsoft => "Microsoft",
    TheAltening => "TheAltening",
    Session => "Session",
});

pub struct Account {
    pub kind: AccountType,
    name: String,
    /// `TokenAccount`: Altening and session accounts.
    token: Option<String>,
    /// `AccountCache`
    username: RefCell<String>,
    uuid: RefCell<String>,
}

impl Account {
    /// `text` is the name, the token or the refresh token.
    pub fn new(kind: AccountType, text: &str) -> Rc<Account> {
        let token = matches!(kind, AccountType::TheAltening | AccountType::Session).then(|| text.to_owned());
        Rc::new(Account { kind, name: text.to_owned(), token, username: RefCell::default(), uuid: RefCell::default() })
    }
    pub fn username(&self) -> String {
        let cached = self.username.borrow();
        if cached.is_empty() { self.name.clone() } else { cached.clone() }
    }
    pub fn uuid(&self) -> Option<String> {
        Some(self.uuid.borrow().clone()).filter(|u| !u.trim().is_empty())
    }
    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }
    /// The account's name and id from its service. Only a cracked one needs none.
    pub fn fetch_info(&self) -> bool {
        if self.kind == AccountType::Cracked {
            self.name.clone_into(&mut self.username.borrow_mut());
            return true;
        }
        eprintln!("[meteor-client] {} accounts cannot be looked up: Horizon gives mods no request for it.", self.kind.text());
        false
    }
    /// `Account.login`: see the top of this file.
    pub fn login(&self) -> bool {
        eprintln!("[meteor-client] Horizon does not let the account be changed while it runs.");
        false
    }
    fn same(&self, other: &Account) -> bool {
        self.kind == other.kind
            && match self.kind {
                AccountType::Cracked => self.username() == other.username(),
                AccountType::Microsoft | AccountType::Session => self.name == other.name,
                AccountType::TheAltening => std::ptr::eq(self, other),
            }
    }
    fn to_tag(&self) -> Compound {
        let mut cache = Compound::new();
        cache.put_str("username", self.username.borrow().as_str()).put_str("uuid", self.uuid.borrow().as_str());
        let mut t = Compound::new();
        t.put_str("type", self.kind.text()).put_str("name", self.name.as_str());
        let token = self.token.as_deref().unwrap_or("");
        if self.kind == AccountType::TheAltening {
            t.put_str("token", token);
        }
        t.put("cache", Tag::Compound(cache));
        if self.kind == AccountType::Session {
            t.put_str("token", token);
        }
        t
    }
    fn from_tag(t: &Compound) -> Option<Rc<Account>> {
        let kind = match t.str_or("type", "") {
            "Cracked" => AccountType::Cracked,
            "Microsoft" => AccountType::Microsoft,
            "TheAltening" => AccountType::TheAltening,
            "Session" => AccountType::Session,
            _ => return None,
        };
        let cache = t.get("cache").and_then(Tag::as_compound)?;
        let complete = t.contains("name")
            && cache.contains("username")
            && cache.contains("uuid")
            && (kind != AccountType::TheAltening || t.contains("token"));
        let token = matches!(kind, AccountType::TheAltening | AccountType::Session).then(|| t.str_or("token", "").to_owned());
        complete.then(|| {
            Rc::new(Account {
                kind,
                name: t.str_or("name", "").to_owned(),
                token,
                username: RefCell::new(cache.str_or("username", "").to_owned()),
                uuid: RefCell::new(cache.str_or("uuid", "").to_owned()),
            })
        })
    }
}

thread_local! {
    static ACCOUNTS: RefCell<Vec<Rc<Account>>> = const { RefCell::new(Vec::new()) };
}

pub fn all() -> Vec<Rc<Account>> {
    ACCOUNTS.with_borrow(Clone::clone)
}
pub fn exists(account: &Account) -> bool {
    ACCOUNTS.with_borrow(|a| a.iter().any(|a| a.same(account)))
}
pub fn add(account: Rc<Account>) {
    ACCOUNTS.with_borrow_mut(|a| a.push(account));
    save();
}
/// `List.remove`: the first equal one.
pub fn remove(account: &Account) {
    let found = ACCOUNTS.with_borrow_mut(|a| a.iter().position(|a| a.same(account)).map(|i| a.remove(i)));
    if found.is_some() {
        save();
    }
}

pub fn to_tag() -> Compound {
    let mut t = Compound::new();
    t.put("accounts", Tag::list(all().iter().map(|a| Tag::Compound(a.to_tag())).collect()));
    t
}
pub fn from_tag(t: &Compound) {
    ACCOUNTS.set(t.list("accounts").iter().filter_map(Tag::as_compound).filter_map(Account::from_tag).collect());
}
pub fn load() {
    if let Some(t) = super::read("accounts") {
        from_tag(&t);
    }
}
pub fn save() {
    super::write("accounts", &to_tag());
}
