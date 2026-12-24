//! `gui.screens.NotebotSongsScreen`
use super::Page;
use super::controls::{button, label, separator};
use super::screens::matches;
use super::settings_ui::window_page;
use super::textbox::text_box;
use super::widget::{Container, Table, dynamic};
use crate::modules::misc::notebot::{self, folder};
use crate::modules::misc::notebot_song::{base_name, file_name, has_decoder};
use std::cell::RefCell;
use std::rc::Rc;

pub fn page() -> Page {
    let filter: Rc<RefCell<String>> = Rc::default();
    window_page("Notebot Songs".to_owned(), move |_, _, view| {
        // Random Song
        let mut random = button("Random Song", |cx, _| {
            cx.later(|host| {
                if let Some(n) = notebot::get() {
                    n.play_random_song(host);
                }
            });
        });
        random.base.min_width = 400.0;
        view.add(random).expand_x();

        // Filter
        let text: Rc<RefCell<String>> = Rc::default();
        let (get, set, f) = (text.clone(), text, filter.clone());
        let mut tb = text_box(
            move || get.borrow().clone(),
            move |_, t| {
                t.clone_into(&mut set.borrow_mut());
                t.trim().clone_into(&mut f.borrow_mut());
            },
        )
        .focused();
        tb.placeholder = "Search for the songs...".to_owned();
        tb.base.min_width = 400.0;
        view.add(tb).expand_x();

        let (key, f) = (filter.clone(), filter.clone());
        view.add(dynamic(move || key.borrow().clone(), move || Box::new(songs(&f.borrow()))));
    })
}

/// `initSongsTable`
fn songs(filter: &str) -> Table {
    let mut table = Table::default();
    let mut found = false;
    match std::fs::read_dir(folder()) {
        Ok(files) => {
            for path in files.filter_map(|f| Some(f.ok()?.path())) {
                if !has_decoder(&path) || !matches(&file_name(&path), filter) {
                    continue;
                }
                found = true;
                let mut line = separator("");
                line.base.min_width = 400.0;
                table.add(line).expand_x();
                table.row();
                table.add(label(base_name(&path))).expand_cell_x();
                let p = path.clone();
                let load = button("Load", move |cx, _| {
                    let p = p.clone();
                    cx.later(move |host| {
                        if let Some(n) = notebot::get() {
                            n.load_song(host, &p);
                        }
                    });
                });
                table.add(load).right();
                let preview = button("Preview", move |cx, _| {
                    let p = path.clone();
                    cx.later(move |host| {
                        if let Some(n) = notebot::get() {
                            n.preview_song(host, &p);
                        }
                    });
                });
                table.add(preview).right();
                table.row();
            }
        }
        Err(_) => {
            table.add(label("Missing meteor-client/notebot folder.")).expand_cell_x();
            table.row();
        }
    }
    if !found {
        table.add(label("No songs found.")).expand_cell_x().center_x();
    }
    table
}
