//! `TitleScreenCredits`, `CommitsScreen`, `SplashManagerMixin` and `MinecraftMixin.setTitle`.
use crate::gui::controls::*;
use crate::gui::settings_ui::window_root;
use crate::gui::widget::*;
use crate::gui::{self, Page};
use crate::json::{self, Json};
use crate::starscript::meteor as starscript;
use crate::systems::config;
use mod_api::{ClientHost, HttpOutcome, ScreenRenderPostEvent, ScreenView};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// `ScreenView.id` of the title screen.
const SCREEN: &str = "title";
/// `ADDON.getCommit()`: the commit this port was made from.
const COMMIT: &str = "746758c08ed41e403bb7c9a97381ff9af0e3a063";
const WEBSITE: &str = "https://meteorclient.com";
const REPO: &str = "MeteorDevelopment/meteor-client";
const BRANCH: &str = "master";
const LINE_HEIGHT: i32 = 9;

// ---------------------------------------------------------------- credits

const WHITE: u32 = 0xFFFF_FFFF;
const GRAY: u32 = 0xFFAA_AAAA;
const RED: u32 = 0xFFFF_5555;
/// `credit.text`: Meteor is the only addon.
const CREDIT: [(&str, u32); 7] = [
    ("Meteor Client", 0xFF91_3DE2),
    (" by ", GRAY),
    ("MineGame159", WHITE),
    (", ", GRAY),
    ("squidoodly", WHITE),
    (" & ", GRAY),
    ("seasnail", WHITE),
];

#[derive(Default)]
struct Credits {
    asked: bool,
    token: Option<u64>,
    /// The red star of a client with newer commits.
    outdated: bool,
}

thread_local! {
    static CREDITS: RefCell<Credits> = RefCell::default();
    static COMMITS: RefCell<Option<(u64, Rc<Commits>)>> = const { RefCell::new(None) };
}

fn credit() -> impl Iterator<Item = (&'static str, u32)> {
    let star = CREDITS.with_borrow(|c| c.outdated).then_some(("*", RED));
    CREDIT.into_iter().chain(star)
}

/// The credit's place: `mc.font.width` of the whole line, to the right with 3 to spare.
fn place(width: f32, text: f32) -> i32 {
    width as i32 - 3 - text.ceil() as i32
}

/// `TitleScreenCredits.render`
pub fn render(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    if event.screen.id != SCREEN || !config::get().title_screen_credits.get() {
        return;
    }
    if !CREDITS.with_borrow_mut(|c| std::mem::replace(&mut c.asked, true)) {
        gui::later_quietly(check);
    }
    let text: f32 = credit().map(|(s, _)| event.draw.text_width(s)).sum();
    TEXT_WIDTH.set(text);
    let mut x = place(gui::gui_width(host), text) as f32;
    for (part, color) in credit() {
        event.draw.text(part, [x, 3.0], color, true);
        x += event.draw.text_width(part);
    }
}

thread_local! {
    static TEXT_WIDTH: Cell<f32> = const { Cell::new(0.0) };
}

/// `Check for latest commits`
fn check(host: &mut dyn ClientHost) {
    let token = crate::http::token();
    match host.http_get(&format!("https://api.github.com/repos/{REPO}/branches/{BRANCH}"), token) {
        Ok(_) => CREDITS.with_borrow_mut(|c| c.token = Some(token)),
        Err(e) => eprintln!("[meteor-client] Could not fetch repository information for addon 'Meteor Client': {e:?}"),
    }
}

/// `TitleScreenCredits.onClicked`: `true` when the press was on the credit.
pub fn clicked(host: &dyn ClientHost, screen: &ScreenView<'_>, button: i32) -> bool {
    if screen.id != SCREEN || button != 0 || !config::get().title_screen_credits.get() {
        return false;
    }
    let text = TEXT_WIDTH.get();
    let [mx, my] = screen.mouse;
    let x = place(gui::gui_width(host), text) as f32;
    let hit = mx >= x && mx <= x + text.ceil() && my >= 3.0 && my <= (3 + LINE_HEIGHT + 2) as f32;
    if hit {
        gui::later(|host| {
            let page = commits_page(host);
            gui::open(host, page);
        });
    }
    hit
}

/// `client_http_response`: `true` when the answer was for one of these requests.
pub fn response(token: u64, outcome: &HttpOutcome) -> bool {
    let (status, body) = match outcome {
        HttpOutcome::Response { status, body } => (*status, json::parse(&String::from_utf8_lossy(body))),
        // `FailedHttpResponse.statusCode`
        _ => (400, None),
    };
    if CREDITS.with_borrow_mut(|c| c.token.take_if(|t| *t == token)).is_some() {
        match status {
            401 => eprintln!("[meteor-client] Invalid authentication token for repository '{REPO}'"),
            403 => eprintln!("[meteor-client] Could not fetch updates for addon 'Meteor Client': Rate-limited by GitHub."),
            404 => eprintln!("[meteor-client] Could not fetch updates for addon 'Meteor Client': GitHub repository '{REPO}' not found."),
            200 => {
                let newest = body.as_ref().and_then(|b| b.get("commit")).and_then(|c| c.get("sha")).and_then(Json::str);
                if newest.is_some_and(|sha| sha != COMMIT) {
                    CREDITS.with_borrow_mut(|c| c.outdated = true);
                }
            }
            _ => {}
        }
        return true;
    }
    let Some((_, commits)) = COMMITS.with_borrow_mut(|c| c.take_if(|(t, _)| *t == token)) else { return false };
    commits.arrived(status, body.as_ref());
    true
}

// ---------------------------------------------------------------- commits

struct Commit {
    sha: String,
    date: String,
    message: String,
}

/// What `CommitsScreen` waits for: the commits, or the status that came instead.
struct Commits {
    locked: Rc<Cell<bool>>,
    result: RefCell<Option<Result<Vec<Commit>, u16>>>,
}

impl Commits {
    fn arrived(&self, status: u16, body: Option<&Json>) {
        let commits = body.filter(|_| status == 200).and_then(|b| b.get("commits")).map(Json::items);
        let result = match commits {
            Some(all) => Ok(all.iter().filter_map(Commit::read).collect()),
            None => Err(status),
        };
        *self.result.borrow_mut() = Some(result);
        self.locked.set(false);
        gui::relayout();
    }
}

impl Commit {
    fn read(c: &Json) -> Option<Self> {
        let inner = c.get("commit")?;
        Some(Commit {
            sha: c.get("sha")?.str()?.to_owned(),
            date: short_date(inner.get("committer")?.get("date")?.str()?),
            message: shortened(inner.get("message")?.str()?),
        })
    }
}

/// `FormatStyle.SHORT` of an ISO date, as Java writes it in English: 3/5/26.
fn short_date(iso: &str) -> String {
    let n = |a: usize, b: usize| iso.get(a..b).and_then(|s| s.parse::<u32>().ok());
    match (n(2, 4), n(5, 7), n(8, 10)) {
        (Some(y), Some(m), Some(d)) => format!("{m}/{d}/{y:02}"),
        _ => iso.to_owned(),
    }
}

/// `CommitsScreen.getMessage`
fn shortened(message: &str) -> String {
    let mut out = " - ".to_owned();
    let mut units = 0;
    for c in message.chars() {
        if units >= 80 || c == '\n' {
            out.push_str("...");
            break;
        }
        out.push(c);
        units += c.len_utf16();
    }
    out
}

fn commits_page(host: &mut dyn ClientHost) -> Page {
    let commits = Rc::new(Commits { locked: Rc::new(Cell::new(true)), result: RefCell::new(None) });
    let token = crate::http::token();
    match host.http_get(&format!("https://api.github.com/repos/{REPO}/compare/{COMMIT}...{BRANCH}"), token) {
        Ok(_) => COMMITS.with_borrow_mut(|c| *c = Some((token, commits.clone()))),
        Err(e) => {
            eprintln!("[meteor-client] Could not ask for the commits: {e:?}");
            commits.arrived(400, None);
        }
    }
    let locked = commits.locked.clone();
    let root = window_root("Commits for Meteor Client".to_owned(), None, move |th, _, view| {
        let gap = th.s(8.0);
        let (key, of) = (commits.clone(), commits.clone());
        // nothing before the answer
        view.add(dynamic(move || key.result.borrow().is_some().to_string(), move || Box::new(content(&of, gap)))).expand_x();
    });
    Page::Locked(locked, root)
}

fn link(url: String) -> impl Fn(&mut Cx, i32) + 'static {
    move |cx, _| {
        let url = url.clone();
        cx.later(move |host| {
            host.open_url(&url);
        });
    }
}

/// `populateHeader`
fn header(message: &str) -> HList {
    let mut l = HList::default();
    l.add(label(message)).expand_x();
    l.add(button("Website", link(WEBSITE.to_owned())));
    l.add(button("GitHub", link(format!("https://github.com/{REPO}/tree/{BRANCH}"))));
    l
}

fn content(commits: &Commits, gap: f64) -> VList {
    let mut v = VList::default();
    match &*commits.result.borrow() {
        None => {}
        Some(Err(status)) => {
            let error = match status {
                400 => "Connection dropped".to_owned(),
                401 => "Unauthorized".to_owned(),
                403 => "Rate-limited".to_owned(),
                404 => "Invalid commit hash".to_owned(),
                n => format!("Error Code: {n}"),
            };
            v.add(header(&format!("There was an error fetching commits: {error}"))).expand_x();
            if *status == 401 {
                v.add(separator("")).pad_top(gap).pad_bottom(gap).expand_x();
                let mut l = HList::default();
                l.add(label("Consider using an authentication token: ")).expand_x();
                l.add(button("Authorization Guide", link("https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/managing-your-personal-access-tokens".to_owned())));
                v.add(l).expand_x();
            }
        }
        Some(Ok(all)) => {
            let n = all.len();
            v.add(header(&if n == 1 { format!("There is {n} new commit") } else { format!("There are {n} new commits") })).expand_x();
            if n > 0 {
                v.add(separator("")).pad_top(gap).pad_bottom(gap).expand_x();
                let mut t = Table::default();
                t.horizontal_spacing = 0.0;
                for c in all {
                    t.add(label(c.date.clone()).secondary()).top().right();
                    t.add(label(c.message.clone()).action(link(format!("https://github.com/{REPO}/commit/{}", c.sha))));
                    t.row();
                }
                v.add(t).expand_x();
            }
        }
    }
    v
}

// ---------------------------------------------------------------- splashes

const SPLASHES: [&str; 7] = [
    "Meteor on Crack!",
    "Star Meteor Client on GitHub!",
    "Based utility mod.",
    "§6MineGame159 §fbased god",
    "§4meteorclient.com",
    "§4Meteor on Crack!",
    "§6Meteor on Crack!",
];
static OVERRIDE: AtomicBool = AtomicBool::new(true);

/// `SplashManagerMixin.onApply`: every other title screen has one of Meteor's splashes.
pub fn splash() -> Option<&'static str> {
    if !config::get().title_screen_splashes.get() {
        return None;
    }
    let i = (crate::utils::random() * SPLASHES.len() as f64) as usize;
    OVERRIDE.fetch_xor(true, Ordering::Relaxed).then(|| SPLASHES[i.min(SPLASHES.len() - 1)])
}

// ---------------------------------------------------------------- window title

static TITLE: Mutex<Option<String>> = Mutex::new(None);

/// `MinecraftMixin.setTitle`: what the window is called instead of the game's own title.
pub fn window_title() -> Option<String> {
    TITLE.lock().ok()?.clone()
}

/// `mc.updateTitle()`
pub fn update_title(host: &dyn ClientHost) {
    let config = config::get();
    let title = config.custom_window_title.get().then(|| {
        let custom = config.custom_window_title_text.get();
        starscript::compile(&custom, "MinecraftMixin")
            .and_then(|script| starscript::run(host, &script, "MinecraftMixin"))
            .unwrap_or(custom)
    });
    if let Ok(mut t) = TITLE.lock() {
        *t = title;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates_and_messages_as_java_writes_them() {
        assert_eq!(super::short_date("2026-03-05T21:07:08Z"), "3/5/26");
        assert_eq!(super::shortened("one\ntwo"), " - one...");
        assert_eq!(super::shortened(&"a".repeat(80)), format!(" - {}", "a".repeat(80)));
        assert_eq!(super::shortened(&"a".repeat(81)), format!(" - {}...", "a".repeat(80)));
    }
}
