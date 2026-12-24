// Meteor's work on the game's books: a support module compiled inside the game's
// `game::books` module (horizon-mod.toml, [[native.module]] "meteor_books").
use super::*;
use mod_meteor_client::gui::books::{self, Ask};

thread_local! {
    /// The pages and the page of the book the title screen was opened from.
    static BEHIND: std::cell::Cell<Option<(Vec<Text>, usize)>> = const { std::cell::Cell::new(None) };
}

/// Every frame: BetterTooltips opening a book from its tooltip, and the book screens' buttons and wheel.
pub fn open_wanted(game: &mut Game<'_>) {
    for ask in books::asked() {
        match ask {
            Ask::Copy => copy(game),
            Ask::Paste(pages, page) => paste(game, pages, page),
            Ask::Turn(forward) => turn(game, forward),
            Ask::Title => {
                if let Some(BookScreen::View { pages, page, .. }) = &game.book {
                    BEHIND.set(Some((pages.clone(), *page)));
                    game.close_book();
                    books::open_title();
                }
            }
            Ask::Log(line) => log::error!("{line}"),
        }
    }
    if books::title_closed(&*game)
        && let Some((pages, page)) = BEHIND.take()
        && game.player.is_some()
    {
        game.open_book(BookScreen::View { pages, page, lectern: None });
    }
    // `setScreen(new BookViewScreen(BookAccess.fromItem(book)))`: a book and quill is only read, too.
    let Some(book) = mod_meteor_client::modules::render::better_tooltips::take_book() else { return };
    let Ok(stack) = crate::game::api_values::stack_value(&book) else { return };
    let pages = view_pages(stack.data());
    game.open_book(BookScreen::View { pages, page: 0, lectern: None });
}

/// `BookAccess.getPage(i).getString()` of every page
pub fn pages_of(stack: &ItemStack) -> Vec<String> {
    view_pages(stack.data()).iter().map(Text::plain).collect()
}

fn copy(game: &mut Game<'_>) {
    match &game.book {
        Some(BookScreen::Edit { pages, page, .. }) => books::copied(pages.clone(), *page as i32, false),
        Some(BookScreen::View { pages, page, .. }) => {
            books::copied(pages.iter().map(Text::plain).collect(), *page as i32, true);
        }
        None => {}
    }
}

/// `updatePageContent`. The Java shows a page outside the book as empty; here the nearest one is shown.
fn paste(game: &mut Game<'_>, new: Vec<String>, current: i32) {
    if let Some(BookScreen::Edit { pages, page, page_edit, .. }) = game.book.as_mut() {
        *page = (current.max(0) as usize).min(new.len().saturating_sub(1));
        page_edit.set_value(&new[*page]);
        *pages = new;
    }
}

/// `pageForward` and `pageBack`: without the sound, which is the page buttons' own.
fn turn(game: &mut Game<'_>, forward: bool) {
    let mut lectern_page = None;
    match game.book.as_mut() {
        Some(BookScreen::Edit { pages, page, page_edit, .. }) => {
            let before = *page;
            if !forward {
                *page = page.saturating_sub(1);
            } else if *page + 1 < pages.len() {
                *page += 1;
            } else if pages.len() < MAX_PAGES {
                pages.push(String::new());
                *page += 1;
            }
            if *page != before {
                page_edit.set_value(&pages[*page].clone());
            }
        }
        Some(BookScreen::View { lectern: Some(key), .. }) => lectern_page = Some(*key),
        Some(BookScreen::View { pages, page, .. }) => {
            *page = if forward { (*page + 1).min(pages.len().saturating_sub(1)) } else { page.saturating_sub(1) };
        }
        None => {}
    }
    if let Some(key) = lectern_page {
        game.lectern_button(key, if forward { 2 } else { 1 });
    }
}
