//! `mixin.BookViewScreenMixin`, `mixin.BookEditScreenMixin` and `EditBookTitleAndAuthorScreen`
use super::controls::{button, label};
use super::settings_ui::{base64, unbase64, window_page};
use super::textbox::text_box;
use super::widget::*;
use crate::inv;
use crate::nbt::{Compound, Tag};
use mod_api::{ClientHost, ItemStack, ScreenWidget, Text};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What the game does with its open book (`native/books.rs`).
pub enum Ask {
    Copy,
    /// The pages and the page to show.
    Paste(Vec<String>, i32),
    /// `pageForward` or `pageBack`
    Turn(bool),
    /// The book goes away for the title screen, which can't open over it, and comes back after.
    Title,
    /// `MeteorClient.LOG.error`
    Log(&'static str),
}

thread_local! {
    static ASKED: RefCell<Vec<Ask>> = const { RefCell::new(Vec::new()) };
    /// The title screen was opened.
    static TITLE: Cell<bool> = const { Cell::new(false) };
}

pub fn asked() -> Vec<Ask> {
    ASKED.with_borrow_mut(std::mem::take)
}
fn ask(what: Ask) {
    ASKED.with_borrow_mut(|a| a.push(what));
}

const CONTENT: &str = "minecraft:written_book_content";
const SIZE: [f32; 2] = [120.0, 20.0];
/// `MemoryStack`'s size, all of it free when a button is pressed.
const STACK: usize = 64 * 1024;

fn is_view(id: &str) -> bool {
    matches!(id, "book_view" | "lectern")
}

/// The written book in the main hand, else in the off hand (`true`).
fn held_book(host: &dyn ClientHost) -> Option<(ItemStack, bool)> {
    let written = |s: Option<ItemStack>| s.filter(|s| inv::is(host, Some(s), "minecraft:written_book"));
    written(inv::main_hand(host)).map(|s| (s, false)).or_else(|| written(inv::off_hand(host)).map(|s| (s, true)))
}

pub fn buttons(host: &dyn ClientHost, screen: &str, widgets: &mut Vec<ScreenWidget>) {
    let view = is_view(screen);
    if !view && screen != "book_edit" {
        return;
    }
    let mut add = |id, text, y| widgets.push(ScreenWidget::button(id, Text::literal(text), [4.0, y, SIZE[0], SIZE[1]]));
    add(if view { "book-copy-view" } else { "book-copy" }, "Copy", 4.0);
    if !view {
        add("book-paste", "Paste", 26.0);
    } else if held_book(host).is_some() {
        add("book-title", "Edit title & author", 26.0);
    }
}

pub fn clicked(id: &str) {
    match id {
        "book-copy" | "book-copy-view" => ask(Ask::Copy),
        "book-paste" => super::later_quietly(paste),
        "book-title" => ask(Ask::Title),
        _ => {}
    }
}

/// `setScreen(new EditBookTitleAndAuthorScreen(..))`, once the book is out of the way
pub fn open_title() {
    super::later(|host| {
        if let Some((book, offhand)) = held_book(host) {
            let page = title_page(host, &book, offhand);
            super::open(host, page);
        }
        TITLE.set(true);
    });
}

/// `mc.setScreen(parent)`: true once, after the title screen is gone.
pub fn title_closed(host: &dyn ClientHost) -> bool {
    TITLE.get() && !super::is_open(host) && TITLE.replace(false)
}

/// `mouseScrolled`: false lets the screen have it.
pub fn scrolled(screen: &str, amount: f64) -> bool {
    if amount == 0.0 || !(is_view(screen) || screen == "book_edit") {
        return false;
    }
    ask(Ask::Turn(amount < 0.0));
    true
}

fn tag_of(pages: Vec<String>, current: i32) -> Compound {
    let mut tag = Compound::new();
    tag.put("pages", Tag::list(pages.into_iter().map(Tag::str).collect()));
    tag.put_int("currentPage", current);
    tag
}

/// The Copy buttons write the tag without compression; Paste reads a compressed one, as in the Java.
pub fn copied(pages: Vec<String>, current: i32, view: bool) {
    super::later_quietly(move |host| {
        let text = base64(&crate::nbt::write(&tag_of(pages, current)));
        if view && text.len() + 1 > STACK {
            crate::chat::error(host, "Could not copy to clipboard: Out of memory.");
        } else {
            host.set_clipboard_text(&text);
        }
    });
}

/// `None`: not base64, nothing happens. `Some(None)`: not a compressed tag.
fn pasted(text: &str) -> Option<Option<(Vec<String>, i32)>> {
    let tag = super::settings_ui::unzipped(&unbase64(text)?);
    Some(tag.map(|tag| {
        let mut pages = tag.strings("pages");
        if pages.is_empty() {
            pages.push(String::new());
        }
        (pages, tag.int_or("currentPage", 0))
    }))
}

fn paste(host: &mut dyn ClientHost) {
    let text = host.clipboard_text().unwrap_or_default();
    if text.is_empty() {
        return;
    }
    match pasted(&text) {
        None => {}
        Some(None) => ask(Ask::Log("Error reading the data from your clipboard")),
        Some(Some((pages, current))) => ask(Ask::Paste(pages, current)),
    }
}

/// `title().get(filtered)`: a filterable text, `{raw: ..}` or the text itself.
fn raw(tag: Option<&mod_api::Tag>) -> String {
    match tag {
        Some(mod_api::Tag::String(s)) => s.to_string_lossy(),
        Some(mod_api::Tag::Compound(c)) => match c.get(&"raw".into()) {
            Some(mod_api::Tag::String(s)) => s.to_string_lossy(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

/// `EditBookTitleAndAuthorScreen`
fn title_page(host: &dyn ClientHost, book: &ItemStack, offhand: bool) -> super::Page {
    let content = match inv::component(host, book, CONTENT) {
        Some(mod_api::Tag::Compound(c)) => c,
        _ => Default::default(),
    };
    let title = Rc::new(RefCell::new(raw(content.get(&"title".into()))));
    let author = Rc::new(RefCell::new(raw(content.get(&"author".into()))));
    window_page("Edit title & author".to_owned(), move |_, _, v| {
        let mut t = Table::default();
        for (name, text) in [("Title", &title), ("Author", &author)] {
            t.add(label(name));
            let (get, set) = (text.clone(), text.clone());
            let mut field = text_box(move || get.borrow().clone(), move |_, t| t.clone_into(&mut set.borrow_mut()));
            field.base.min_width = 220.0;
            t.add(field).expand_x();
            t.row();
        }
        let (title, author, mut content) = (title.clone(), author.clone(), content.clone());
        t.add(button("Done", move |cx, _| {
            let title = title.borrow().clone();
            let mut passed = mod_api::Compound::default();
            passed.insert("raw".into(), mod_api::Tag::String(title.as_str().into()));
            content.insert("title".into(), mod_api::Tag::Compound(passed));
            content.insert("author".into(), mod_api::Tag::String(author.borrow().as_str().into()));
            // a click on a screen has no game at hand, the end of the frame has
            let content = content.clone();
            cx.later(move |host| {
                crate::commands::items::set_hand_component(&*host, offhand, CONTENT, mod_api::Tag::Compound(content));
                let slot = if offhand { inv::OFFHAND } else { inv::selected(&*host) };
                crate::client::sign_book(slot, title);
                super::close(host);
            });
        }))
        .expand_x();
        v.add(t).expand_x();
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_is_not_compressed_and_paste_wants_it_so() {
        let tag = tag_of(vec!["one".into(), "zwei \u{e4}".into()], 1);
        // what Copy writes is a plain tag: `readCompressed` refuses it
        let copied = base64(&crate::nbt::write(&tag));
        let back = crate::nbt::read(&unbase64(&copied).unwrap()).unwrap();
        assert_eq!((back.strings("pages"), back.int_or("currentPage", 0)), (tag.strings("pages"), 1));
        assert_eq!(pasted(&copied), Some(None));
        let zipped = base64(&crate::gui::settings_ui::zipped(&tag).unwrap());
        assert_eq!(pasted(&zipped), Some(Some((vec!["one".into(), "zwei \u{e4}".into()], 1))));
        assert_eq!(pasted("not base64!"), None);
        let empty = base64(&crate::gui::settings_ui::zipped(&Compound::new()).unwrap());
        assert_eq!(pasted(&empty), Some(Some((vec![String::new()], 0))));
    }

    #[test]
    fn wheel_turns_books_only() {
        assert!(scrolled("book_view", -1.0) && scrolled("book_edit", 1.0));
        assert!(!scrolled("book_sign", 1.0) && !scrolled("book_view", 0.0));
        assert!(matches!(asked()[..], [Ask::Turn(true), Ask::Turn(false)]));
    }
}
