//! `JoinMultiplayerScreenMixin`, `ProxiesScreen`, `ProxiesImportScreen` and `gui.screens.accounts`.
use super::controls::*;
use super::settings_ui::{settings_widget, window_page, window_root};
use super::tabs::{edit_screen, tab_table};
use super::textbox::text_box;
use super::theme::Col;
use super::widget::*;
use super::{Page, containers};
use crate::systems::accounts::{self, Account, AccountType};
use crate::systems::config::{self, ButtonPosition};
use crate::systems::proxies::{self, Proxy, Status};
use mod_api::{ClientHost, ScreenRenderPostEvent, ScreenWidget, Text};
use std::cell::{Cell as Value, RefCell};
use std::rc::Rc;
use std::time::Instant;

// ---------------------------------------------------------------- the multiplayer screen

/// Which system a [`Page::System`] is about.
#[derive(Clone, Copy, PartialEq)]
pub enum System {
    Proxies,
    Accounts,
}

const BUTTON: [f32; 2] = [75.0, 20.0];
const MARGIN: f32 = 3.0;
const GAP: f32 = 2.0;
const SCREEN: &str = "multiplayer";

thread_local! {
    static USER: RefCell<String> = RefCell::new("Player".to_owned());
}

/// `mc.getUser().getName()`.
pub fn user() -> String {
    USER.with_borrow(Clone::clone)
}

/// `minecraft.getUser().getName()`, told by `src/mixin/gui/user_name.rs`.
pub fn note_user(name: &str) {
    USER.with_borrow_mut(|u| {
        if u != name {
            name.clone_into(u);
        }
    });
}

pub fn buttons(host: &dyn ClientHost, screen: &mod_api::ScreenView<'_>, widgets: &mut Vec<ScreenWidget>) {
    if screen.id != SCREEN {
        return;
    }
    let config = config::get();
    let (accounts, proxies) = (config.account_button_anchor.get(), config.proxies_button_anchor.get());
    let scale = super::gui_scale(host);
    let [width, height] = super::window_size(host).map(|n| (n / scale).ceil() as f32);
    for (id, label, anchor, other) in [("accounts", "Accounts", accounts, proxies), ("proxies", "Proxies", proxies, accounts)] {
        if anchor == ButtonPosition::Hidden {
            continue;
        }
        let first = id == "accounts";
        let shift = if anchor == other { BUTTON[0] + GAP } else { 0.0 };
        let left = MARGIN + if first { shift } else { 0.0 };
        let right = width - MARGIN - BUTTON[0] - if first { 0.0 } else { shift };
        let bottom = height - MARGIN - BUTTON[1];
        let [x, y] = match anchor {
            ButtonPosition::TopLeft => [left, MARGIN],
            ButtonPosition::BottomLeft => [left, bottom],
            ButtonPosition::BottomRight => [right, bottom],
            _ => [right, MARGIN],
        };
        widgets.push(ScreenWidget::button(id, Text::literal(label), [x, y, BUTTON[0], BUTTON[1]]));
    }
}

pub fn clicked(id: &str) {
    match id {
        "accounts" => super::later(|host| super::open(host, accounts_page())),
        "proxies" => super::later(|host| super::open(host, proxies_page())),
        _ => {}
    }
}

pub fn draw_status(event: &mut ScreenRenderPostEvent<'_>) {
    let config = config::get();
    if event.screen.id != SCREEN || !(config.show_account_status.get() || config.show_proxies_status.get()) {
        return;
    }
    const WHITE: u32 = 0xFFFF_FFFF;
    const GRAY: u32 = 0xFFAF_AFAF;
    // to the right of the buttons in this corner
    let there = [config.proxies_button_anchor.get(), config.account_button_anchor.get()];
    let x = MARGIN as i32 + there.iter().filter(|p| **p == ButtonPosition::TopLeft).count() as i32 * (BUTTON[0] + GAP) as i32;
    let mut y = MARGIN as i32;
    let mut line = |y: i32, left: &str, right: &str| {
        event.draw.text(left, [x as f32, y as f32], WHITE, true);
        if !right.is_empty() {
            let x = x + event.draw.text_width(left).ceil() as i32;
            event.draw.text(right, [x as f32, y as f32], GRAY, true);
        }
    };
    if config.show_account_status.get() {
        line(y, "Logged in as ", &crate::modules::player::name_protect::get_name(user()));
        y += 9 + 2;
    }
    if !config.show_proxies_status.get() {
        return;
    }
    match proxies::get().enabled() {
        Some(p) => {
            let name = p.name.get();
            let name = if name.is_empty() { name } else { format!("({name}) ") };
            line(y, "Using proxy ", &format!("{name}{}:{}", p.address.get(), p.port.get()));
        }
        None => line(y, "Not using a proxy", ""),
    }
}

// ---------------------------------------------------------------- proxies

const RED: Col = Col::new(255, 0, 0);
const GREEN: Col = Col::new(0, 255, 0);
const GRAY: Col = Col::new(128, 128, 128);
const ORANGE: Col = Col::new(255, 200, 0);

fn status_text(p: &Proxy) -> (String, Col) {
    match p.state.status() {
        Status::Unchecked => (String::new(), GRAY),
        Status::Checking => ("...".to_owned(), GRAY),
        Status::Dead => ("X".to_owned(), RED),
        Status::Alive => (format!("{}ms", p.state.latency()), GREEN),
    }
}

/// `getNext`, every fourth tick from `start` on.
fn busy(start: Instant, idle: &'static str) -> &'static str {
    match start.elapsed().as_millis() / 200 {
        0 => idle,
        n => ["ooo", "0oo", "o0o", "oo0"][(n as usize - 1) % 4],
    }
}

pub fn proxies_page() -> Page {
    Page::System(System::Proxies, window_root("Proxies".to_owned(), None, |_, _, v| {
        tab_table(v, proxies_key, proxies_table);
        let mut l = HList::default();
        l.add(button("New", |cx, _| cx.later(|host| super::open(host, edit_proxy(Proxy::built(), true))))).expand_x();
        l.add(button("Import", |_, _| {
            crate::files::open("txt", |host, file| super::open(host, import_page(&file)));
        }))
        .expand_x();
        let since: Rc<Value<Option<Instant>>> = Rc::default();
        l.add(dynamic(
            move || {
                if !proxies::get().refreshing() {
                    since.set(None);
                    return "Refresh".to_owned();
                }
                let start = since.get().unwrap_or_else(Instant::now);
                since.set(Some(start));
                busy(start, "Refresh").to_owned()
            },
            {
                let shown: Rc<Value<Option<Instant>>> = Rc::default();
                move || {
                    let start = proxies::get().refreshing().then(|| shown.get().unwrap_or_else(Instant::now));
                    shown.set(start);
                    let text = start.map_or("Refresh", |s| busy(s, "Refresh"));
                    Box::new(button(text, |_, _| proxies::get().check(true)))
                }
            },
        ))
        .expand_x();
        l.add(dynamic(
            || proxies::get().refreshing().to_string(),
            || {
                let (text, confirm) = if proxies::get().refreshing() { ("---", "---") } else { ("Cleanup", "Confirm") };
                Box::new(confirmed_button(text, confirm, |_| proxies::get().clean()))
            },
        ))
        .expand_x();
        l.add(icon_button("edit", "Proxies Config", |cx, _| {
            cx.later(|host| {
                super::open(host, window_page("Proxies Config".to_owned(), |th, win, v| {
                    let mut list = settings_widget(th, &proxies::get().settings, win);
                    list.base.min_width = 400.0;
                    v.add(list).expand_x();
                }));
            });
        }));
        v.add(l).expand_x();
    }))
}

fn proxies_key() -> String {
    let row = |p: &Rc<Proxy>| {
        format!("{:p}{}\n{}\n{}\n{}", Rc::as_ptr(p), p.name.get(), p.kind.get().text(), p.address.get(), p.port.get())
    };
    proxies::get().all().iter().map(row).collect()
}

fn proxies_table() -> Table {
    let mut t = Table::default();
    for p in proxies::get().all() {
        let (on, set) = (p.clone(), p.clone());
        t.add(checkbox(move || on.enabled.get(), move |_, v| proxies::get().set_enabled(&set, v)));
        t.add(label(p.name.get()));
        t.add(label(format!("({})", p.kind.get().text())).secondary());
        let mut ip = HList { spacing: 0.0, ..HList::default() };
        ip.add(label(p.address.get()));
        ip.add(label(":").secondary());
        ip.add(label(p.port.get().to_string()));
        t.add(ip).expand_cell_x();
        let (key, shown) = (p.clone(), p.clone());
        t.add(dynamic(move || status_text(&key).0, move || {
            let (text, color) = status_text(&shown);
            Box::new(label(text).color(color))
        }));
        let check = p.clone();
        t.add(icon_button("reset", "Refresh", move |_, _| check.check()));
        let edit = p.clone();
        t.add(icon_button("edit", "", move |cx, _| {
            let p = edit.clone();
            cx.later(move |host| super::open(host, edit_proxy(p, false)));
        }));
        t.add(minus(move |_, _| proxies::get().remove(&p)));
        t.row();
    }
    t
}

/// `EditProxyScreen`
fn edit_proxy(p: Rc<Proxy>, is_new: bool) -> Page {
    let shown = p.clone();
    edit_screen(
        if is_new { "New" } else { "Edit" },
        is_new,
        move |th, win| settings_widget(th, &shown.settings, win),
        move |_| {
            p.check();
            p.resolves() && (!is_new || proxies::get().add(&p))
        },
    )
}

fn import_page(file: &std::path::Path) -> Page {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // read once: the page is built again when the window changes
    let log = file.is_file().then(|| match std::fs::read(file).map(String::from_utf8) {
        Ok(Ok(text)) => Some(text.lines().map(import_line).collect::<Vec<_>>()),
        Ok(Err(_)) | Err(_) => {
            eprintln!("[meteor-client] An error occurred while importing the proxy file");
            None
        }
    });
    window_page("Import Proxies".to_owned(), move |_, _, v| {
        match &log {
            Some(lines) => {
                v.add(label(format!("Importing proxies from {name}...")).color(GREEN));
                let mut list = VList::default();
                for (text, color) in lines.iter().flatten() {
                    list.add(label(text.clone()).color(*color));
                }
                v.add(containers::section("Log", false, list, |_| {}));
                if let Some(lines) = lines {
                    let (success, all) = (lines.iter().filter(|l| l.1 == GREEN).count(), lines.len());
                    let part = success as f32 / all as f32;
                    let mix = |a: i32, b: i32| (a as f32 + (b - a) as f32 * part) as i32;
                    let color = Col::new(mix(255, 0), mix(0, 255), 0);
                    v.add(label(format!("Successfully imported {success}/{all} proxies.")).color(color));
                }
            }
            None => {
                v.add(label("Invalid File!"));
            }
        }
        v.add(separator("")).expand_x();
        v.add(button("Check proxies", |cx, _| {
            proxies::get().check(false);
            cx.later(super::back);
        }))
        .expand_x();
        v.add(button("Back", |cx, _| cx.later(super::back))).expand_x();
    })
}

fn import_line(line: &str) -> (String, Col) {
    match proxies::parse(line) {
        None => (format!("Unrecognised proxy format: {line}"), RED),
        Some(p) if proxies::get().add(&p) => (format!("Imported proxy: {}", p.name.get()), GREEN),
        Some(p) => (format!("Proxy already exists: {}", p.name.get()), ORANGE),
    }
}

// ---------------------------------------------------------------- accounts

pub fn accounts_page() -> Page {
    Page::System(System::Accounts, window_root("Accounts".to_owned(), None, |_, _, v| {
        for account in accounts::all() {
            v.add(account_row(account)).expand_x();
        }
        let mut l = HList::default();
        type Make = fn() -> Page;
        let pages: [(&str, Make); 4] = [
            ("Cracked", || add_page("Add Cracked Account", "Name: ", "seasnail8169", AccountType::Cracked)),
            ("Altening", || add_page("Add The Altening Account", "Token: ", "", AccountType::TheAltening)),
            ("Session", || add_page("Add Session Account", "Access Token: ", "", AccountType::Session)),
            ("Microsoft", microsoft_page),
        ];
        for (name, page) in pages {
            l.add(button(name, move |cx, _| cx.later(move |host| super::open(host, page())))).expand_x();
        }
        v.add(l).expand_x();
    }))
}

/// `WAccount`
fn account_row(account: Rc<Account>) -> HList {
    let mut row = HList::default();
    let name = account.username();
    row.add(head(account.uuid().as_deref()));
    let mut shown = label(name.clone());
    if USER.with_borrow(|u| u.to_lowercase() == name.to_lowercase()) {
        shown = shown.color(super::theme::get().logged_in.get());
    }
    row.add(shown);
    row.add(label(format!("({})", account.kind.text())).secondary()).expand_cell_x().right();
    if account.token().is_some() {
        let a = account.clone();
        row.add(button("Info", move |cx, _| {
            let a = a.clone();
            cx.later(move |host| super::open(host, info_page(a)));
        }));
    }
    let a = account.clone();
    row.add(button("Login", move |_, _| {
        if a.fetch_info() && a.login() {
            accounts::save();
        }
        super::relayout();
    }));
    row.add(confirmed_minus(move |_| {
        accounts::remove(&account);
        super::later(|_| {});
    }));
    row
}

/// `AccountInfoScreen`
fn info_page(account: Rc<Account>) -> Page {
    window_page(format!("{} details", account.username()), move |_, _, v| {
        let token = account.token().unwrap_or("").to_owned();
        let session = account.kind == AccountType::Session;
        let mut l = HList::default();
        l.add(label(if session { String::new() } else { format!("{} token:", account.kind.text()) }));
        l.add(label(if session { "Click to copy Token".to_owned() } else { token.clone() }).color(GRAY)).pad(5.0);
        l.add(button("Copy", move |cx, _| {
            let token = token.clone();
            cx.later(move |host| {
                host.set_clipboard_text(&token);
            });
        }));
        v.add(l).expand_x();
    })
}

/// `AccountsScreen.addAccount`
fn add_account(host: &mut dyn ClientHost, account: Rc<Account>) {
    if !account.fetch_info() {
        return;
    }
    accounts::add(account.clone());
    if account.login() {
        accounts::save();
    }
    super::back(host);
}

/// `AddCrackedAccountScreen`, `AddAlteningAccountScreen` and `AddSessionAccountScreen`.
fn add_page(title: &str, field: &'static str, placeholder: &'static str, kind: AccountType) -> Page {
    let typed: Rc<RefCell<String>> = Rc::default();
    window_page(title.to_owned(), move |_, _, v| {
        let mut t = Table::default();
        t.add(label(field));
        let (get, set) = (typed.clone(), typed.clone());
        let mut text = text_box(move || get.borrow().clone(), move |_, t| t.clone_into(&mut set.borrow_mut())).focused();
        text.placeholder = placeholder.to_owned();
        if kind == AccountType::Cracked {
            // `StringUtil.isValidPlayerName`
            text.filter = |_, _, c| ('!'..='~').contains(&c);
        }
        text.base.min_width = 400.0;
        t.add(text).expand_x();
        t.row();
        let typed = typed.clone();
        let mut add = button("Add", move |cx, _| {
            let text = typed.borrow().clone();
            let text = if kind == AccountType::Cracked { text.trim() } else { text.as_str() };
            let account = Account::new(kind, text);
            let wanted = match kind {
                AccountType::Cracked => text.encode_utf16().count() <= 16 && !accounts::exists(&account),
                _ => !text.is_empty(),
            };
            if wanted {
                cx.later(move |host| add_account(host, account));
            }
        });
        add.enter = true;
        t.add(add).expand_x();
        v.add(t);
    })
}

/// `AddMicrosoftAccountScreen`. Asking Microsoft for the link needs a request with a body, which
/// Horizon does not give a mod, so there is none to open or copy.
fn microsoft_page() -> Page {
    Page::Stays(window_root("Add Microsoft Account".to_owned(), None, |_, _, v| {
        v.add(label("Please select the account to log into in your browser."));
        v.add(label("If the link does not automatically open in a few seconds, copy it into your browser."));
        let mut l = HList::default();
        l.add(button("Copy link", |_, _| {
            eprintln!("[meteor-client] No Microsoft login link: Horizon gives mods no request to ask for one.");
        }))
        .expand_x();
        l.add(button("Cancel", |cx, _| cx.later(super::back))).expand_x();
        v.add(l).expand_x();
    }))
}
