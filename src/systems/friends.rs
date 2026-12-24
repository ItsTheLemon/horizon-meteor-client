//! `systems.friends.Friends` and `friends.nbt`, with the names and ids Mojang gives (`updateInfo`).
use crate::nbt::{Compound, Tag};
use mod_api::{ClientHost, HttpOutcome};
use std::cell::RefCell;

#[derive(Clone)]
pub struct Friend {
    pub name: String,
    /// Undashed hex.
    pub id: Option<String>,
}

/// A question to Mojang: whose, by id or by name, and the token of its answer.
struct Question {
    token: u64,
    name: String,
    by_id: bool,
}

thread_local! {
    static ASKED: RefCell<Vec<Question>> = const { RefCell::new(Vec::new()) };
    /// `headTexture != null`: friends whose answer came this session.
    static KNOWN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static FRIENDS: RefCell<Vec<Friend>> = RefCell::default();
}

pub fn all() -> Vec<Friend> {
    FRIENDS.with_borrow(Clone::clone)
}
pub fn is_friend(name: &str) -> bool {
    FRIENDS.with_borrow(|f| f.iter().any(|f| f.name.eq_ignore_ascii_case(name)))
}

fn insert(f: Friend) -> bool {
    if f.name.is_empty() || f.name.contains(' ') || is_friend(&f.name) {
        return false;
    }
    FRIENDS.with_borrow_mut(|all| all.push(f));
    true
}

pub fn add(name: &str) -> bool {
    add_with_id(name, None)
}

/// `add(new Friend(name, id))`
pub fn add_with_id(name: &str, id: Option<u128>) -> bool {
    let added = insert(Friend { name: name.to_owned(), id: id.map(|id| format!("{id:032x}")) });
    if added {
        save();
    }
    added
}

fn ask(host: &mut dyn ClientHost, name: &str, id: Option<&str>) {
    let url = match id {
        Some(id) => format!("https://sessionserver.mojang.com/session/minecraft/profile/{id}"),
        None => format!("https://api.mojang.com/users/profiles/minecraft/{name}"),
    };
    let token = crate::http::token();
    match host.http_get(&url, token) {
        Ok(_) => ASKED.with_borrow_mut(|a| a.push(Question { token, name: name.to_owned(), by_id: id.is_some() })),
        Err(_) => eprintln!("[meteor-client] Error while trying to update info for friend '{name}'"),
    }
}

/// `Friend.updateInfo`: by id, then by name.
pub fn update_info(host: &mut dyn ClientHost, name: &str) {
    let id = FRIENDS.with_borrow(|f| f.iter().find(|f| f.name == name).map(|f| f.id.clone()));
    if let Some(id) = id {
        ask(host, name, id.as_deref());
    }
}

/// `if (friend.headTextureNeedsUpdate()) friend.updateInfo()`, for all of them.
pub fn update_missing_heads(host: &mut dyn ClientHost) {
    for f in all() {
        let waiting = ASKED.with_borrow(|a| a.iter().any(|q| q.name == f.name));
        if !waiting && !KNOWN.with_borrow(|k| k.contains(&f.name)) {
            update_info(host, &f.name);
        }
    }
}

/// `client_http_response`: `true` when the answer was for a friend.
pub fn response(host: &mut dyn ClientHost, token: u64, outcome: &HttpOutcome) -> bool {
    let asked = ASKED.with_borrow_mut(|a| a.iter().position(|q| q.token == token).map(|i| a.swap_remove(i)));
    let Some(q) = asked else { return false };
    let found = match outcome {
        HttpOutcome::Response { status: 200, body } => {
            let body = String::from_utf8_lossy(body);
            json_string(&body, "name").zip(json_string(&body, "id"))
        }
        _ => None,
    };
    if found.is_none() && q.by_id {
        ask(host, &q.name, None);
        return true;
    }
    // no such account: cracked ones have no id. No answer at all changes nothing
    if found.is_none() && matches!(outcome, HttpOutcome::Failed(_)) {
        return true;
    }
    FRIENDS.with_borrow_mut(|all| {
        let Some(f) = all.iter_mut().find(|f| f.name == q.name) else { return };
        match found {
            Some((name, id)) => {
                KNOWN.with_borrow_mut(|k| k.push(name.clone()));
                (f.name, f.id) = (name, Some(id.replace('-', "")));
            }
            None => f.id = None,
        }
    });
    crate::gui::relayout();
    true
}

/// The first string named `key` in a flat JSON object.
fn json_string(json: &str, key: &str) -> Option<String> {
    let rest = json.split_once(&format!("\"{key}\""))?.1.trim_start().strip_prefix(':')?;
    let value = rest.trim_start().strip_prefix('"')?;
    Some(value[..value.find('"')?].to_owned())
}

pub fn remove(name: &str) {
    FRIENDS.with_borrow_mut(|f| f.retain(|f| f.name != name));
    save();
}

pub fn to_tag() -> Compound {
    let list = all()
        .iter()
        .map(|f| {
            let mut t = Compound::new();
            t.put_str("name", &f.name);
            if let Some(id) = &f.id {
                t.put_str("id", id);
            }
            Tag::Compound(t)
        })
        .collect();
    let mut t = Compound::new();
    t.put("friends", Tag::list(list));
    t
}

pub fn from_tag(tag: &Compound) {
    FRIENDS.with_borrow_mut(Vec::clear);
    for t in tag.list("friends").iter().filter_map(Tag::as_compound) {
        let id = t.str_or("id", "");
        let id = (!id.is_empty()).then(|| id.replace('-', ""));
        insert(Friend { name: t.str_or("name", "").to_owned(), id });
    }
    FRIENDS.with_borrow_mut(|f| f.sort_by_key(|f| f.name.to_lowercase()));
}

pub fn load() {
    if let Some(t) = super::read("friends") {
        from_tag(&t);
    }
}
pub fn save() {
    super::write("friends", &to_tag());
}
