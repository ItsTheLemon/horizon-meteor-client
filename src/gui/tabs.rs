//! `gui.tabs.builtin`: the Config, GUI, Friends, Macros and Profiles tabs and the screens they open.
use super::containers;
use super::controls::*;
use super::prompts::Prompt;
use super::settings_ui::{self, settings_widget, window_page};
use super::textbox::text_box;
use super::theme::Theme;
use super::widget::*;
use super::{Page, screens::Tab};
use crate::settings::Setting;
use crate::systems::{friends, macros, profiles};
use mod_api::ClientHost;
use std::cell::{Cell as Value, RefCell};
use std::rc::Rc;

/// `theme.table()` of a tab: 400 wide, made again when `key` changes.
pub(super) fn tab_table(
    view: &mut containers::View,
    key: impl Fn() -> String + 'static,
    build: impl Fn() -> Table + 'static,
) {
    let mut table = dynamic(key, move || Box::new(build()));
    table.base_mut().min_width = 400.0;
    view.add(table).expand_x();
    view.add(separator("")).expand_x();
}

// ---------------------------------------------------------------- path manager

/// `PathManagerScreen`.
pub(super) fn path_manager_tab(v: &mut containers::View) {
    let typed: Rc<RefCell<String>> = Rc::default();
    let (get, set, key) = (typed.clone(), typed.clone(), typed.clone());
    let mut filter = text_box(move || get.borrow().clone(), move |_, t| t.clone_into(&mut set.borrow_mut())).focused();
    filter.base.min_width = 400.0;
    v.add(filter).expand_x();
    v.add(dynamic(
        move || key.borrow().trim().to_owned(),
        move || Box::new(settings_ui::filtered_settings(&crate::pathing::settings::all(), typed.borrow().trim())),
    ))
    .expand_x();
}

// ---------------------------------------------------------------- friends

pub(super) fn friends_tab(v: &mut containers::View) {
    tab_table(
        v,
        || friends::all().iter().map(|f| format!("{} {:?}", f.name, f.id)).collect::<Vec<_>>().join("\n"),
        || {
            super::later_quietly(friends::update_missing_heads);
            let mut t = Table::default();
            for f in friends::all() {
                t.add(head(f.id.as_deref()));
                t.add(label(f.name.clone()));
                t.add(minus(move |_, _| friends::remove(&f.name))).expand_cell_x().right();
                t.row();
            }
            t
        },
    );
    let typed: Rc<RefCell<String>> = Rc::default();
    let mut list = HList::default();
    let (get, set) = (typed.clone(), typed.clone());
    let mut name = text_box(move || get.borrow().clone(), move |_, t| t.clone_into(&mut set.borrow_mut())).focused();
    name.filter = |_, _, c| c != ' ';
    let refocus: Rc<Value<bool>> = name.refocus.clone();
    list.add(name).expand_x();
    let mut add = plus(move |cx, _| {
        let name = typed.borrow().trim().to_owned();
        if friends::add(&name) {
            typed.borrow_mut().clear();
            refocus.set(true);
            cx.later(move |host| friends::update_info(host, &name));
        }
    });
    add.enter = true;
    list.add(add);
    v.add(list).expand_x();
}

// ---------------------------------------------------------------- macros

pub(super) fn macros_tab(v: &mut containers::View) {
    tab_table(
        v,
        || macros::all().iter().map(|m| format!("{}{}", m.name.get(), m.keybind.get())).collect::<Vec<_>>().join("\n"),
        || {
            let mut t = Table::default();
            for m in macros::all() {
                t.add(label(format!("{} ({})", m.name.get(), m.keybind.get())));
                let edit = m.clone();
                t.add(icon_button("edit", "", move |cx, _| {
                    let m = edit.clone();
                    cx.later(move |host| super::open(host, edit_macro(m, false)));
                }))
                .expand_cell_x()
                .right();
                t.add(confirmed_minus(move |_| macros::remove(&m)));
                t.row();
            }
            t
        },
    );
    v.add(button("Create", |cx, _| cx.later(|host| super::open(host, edit_macro(macros::Macro::new(), true)))))
        .expand_x();
}

/// `EditSystemScreen`.
pub(super) fn edit_screen(
    title: &str,
    is_new: bool,
    settings: impl Fn(&Theme, [f64; 2]) -> VList + 'static,
    save: impl Fn(&mut dyn ClientHost) -> bool + 'static,
) -> Page {
    let save = Rc::new(save);
    window_page(title.to_owned(), move |th, win, view| {
        let mut list = settings(th, win);
        list.base.min_width = 400.0;
        view.add(list).expand_x();
        view.add(separator("")).expand_x();
        let save = save.clone();
        let mut done = button(if is_new { "Create" } else { "Save" }, move |cx, _| {
            let save = save.clone();
            cx.later(move |host| {
                if save(host) {
                    super::back(host);
                }
            });
        });
        done.enter = true;
        view.add(done).expand_x();
    })
}

fn edit_macro(m: Rc<macros::Macro>, is_new: bool) -> Page {
    let shown = m.clone();
    edit_screen(
        if is_new { "New" } else { "Edit" },
        is_new,
        move |th, win| settings_widget(th, &shown.settings, win),
        move |_| macros::commit(&m, is_new),
    )
}

// ---------------------------------------------------------------- profiles

pub(super) fn profiles_tab(v: &mut containers::View) {
    tab_table(
        v,
        || profiles::all().iter().map(|p| p.name.get()).collect::<Vec<_>>().join("\n"),
        || {
            let mut t = Table::default();
            for p in profiles::all() {
                t.add(label(p.name.get())).expand_cell_x();
                let save = p.clone();
                t.add(confirmed_button("Save", "Confirm", move |_| save.save())).right();
                let load = p.clone();
                t.add(button("Load", move |cx, _| {
                    let p = load.clone();
                    cx.later(move |host| p.load(host));
                }));
                let export = p.clone();
                t.add(button("Export", move |cx, _| {
                    let p = export.clone();
                    cx.later(move |host| super::open(host, export_profile(p)));
                }));
                let edit = p.clone();
                t.add(icon_button("edit", "", move |cx, _| {
                    let p = edit.clone();
                    cx.later(move |host| super::open(host, edit_profile(p, false)));
                }));
                t.add(confirmed_minus(move |_| profiles::remove(&p)));
                t.row();
            }
            t
        },
    );
    let mut l = HList::default();
    let mut create =
        button("Create", |cx, _| cx.later(|host| super::open(host, edit_profile(profiles::Profile::new(), true))));
    create.base.tooltip = Some("Create new profile".to_owned());
    l.add(create).expand_x();
    let mut import = button("Import", |_, _| crate::files::open("nbt", import_profile));
    import.base.tooltip = Some("Import profile".to_owned());
    l.add(import).expand_x();
    v.add(l).expand_x();
}

fn import_profile(host: &mut dyn ClientHost, file: std::path::PathBuf) {
    match profiles::import(&file) {
        Ok(Some(name)) => eprintln!("[meteor-client] Successfully imported profile '{name}'."),
        Ok(None) => {}
        Err(e) => {
            eprintln!("[meteor-client] Error importing profile: {e}");
            Prompt::new("Failure importing profile")
                .message("There was an error importing the profile.")
                .message(format!("Error: {e}"))
                .always()
                .ok(host);
        }
    }
    super::relayout();
}

fn edit_profile(p: Rc<profiles::Profile>, is_new: bool) -> Page {
    let shown = p.clone();
    edit_screen(
        if is_new { "New Profile" } else { "Edit Profile" },
        is_new,
        move |th, win| settings_widget(th, &shown.settings, win),
        move |_| profiles::commit(&p, is_new),
    )
}

/// `ExportProfileScreen`.
fn export_profile(p: Rc<profiles::Profile>) -> Page {
    let wanted: Rc<Vec<Value<bool>>> =
        Rc::new([&p.hud, &p.macros, &p.modules, &p.waypoints].map(|s| Value::new(s.get())).into());
    window_page("Export Profile".to_owned(), move |_, _, view| {
        view.add(label("Select which profile settings to export."));
        let mut container = VList::default();
        container.base.min_width = 400.0;
        container.add(separator("")).expand_x();
        let mut line = |s: &Setting<bool>, i: usize| {
            use crate::settings::AnySetting;
            let mut list = HList::default();
            list.add(label(s.title()).tooltip(s.description()));
            let (get, set) = (wanted.clone(), wanted.clone());
            list.add(checkbox(move || get[i].get(), move |_, v| set[i].set(v))).expand_cell_x().right();
            container.add(list).expand_x();
        };
        for (i, s) in [&p.hud, &p.macros, &p.modules, &p.waypoints].into_iter().enumerate() {
            line(s, i);
        }
        view.add(container).expand_x();
        view.add(separator("")).expand_x();
        let (p, wanted) = (p.clone(), wanted.clone());
        view.add(button("Export profile", move |_, _| {
            let (p, wanted) = (p.clone(), wanted.clone());
            crate::files::save(move |host, file| {
                let [hud, macros, modules, waypoints] = [0, 1, 2, 3].map(|i| wanted[i].get());
                let result = p.export(&file, hud, macros, modules, waypoints);
                super::back(host);
                if let Err(e) = result {
                    let name = p.name.get();
                    eprintln!("[meteor-client] Error serialising profile {name} to a file: {e}");
                    Prompt::new("Failure exporting profile")
                        .message(format!("There was an error serialising or exporting the profile {name}."))
                        .message(format!("Error: {e}"))
                        .always()
                        .ok(host);
                }
            });
        }))
        .expand_x();
    })
}

// ---------------------------------------------------------------- GUI

fn reopen_gui_tab(cx: &mut Cx) {
    cx.later(|host| super::open(host, Page::Tab(Tab::Gui)));
}

pub(super) fn gui_tab(th: &Theme, view: &mut containers::View, win: [f64; 2]) {
    let mut opts = HList::default();
    opts.add(label("Theme:"));
    let names: Vec<String> = super::theme::names().iter().map(|n| (*n).to_owned()).collect();
    let current = names.iter().position(|n| n == th.name).unwrap_or(0);
    opts.add(dropdown(names, move || current, |cx, i| {
        super::theme::select(super::theme::names()[i]);
        reopen_gui_tab(cx);
    }));
    opts.add(button("Reset Layout", |cx, _| cx.th.windows.borrow_mut().clear())).expand_x();
    opts.add(button("Reset Colors", |cx, _| {
        cx.th.settings.reset();
        reopen_gui_tab(cx);
    }))
    .right();
    opts.add(icon_button("copy", "Copy config", |cx, _| settings_ui::copy_nbt(cx.host, &cx.th.to_tag())));
    opts.add(icon_button("paste", "Paste config", |cx, _| {
        if let Some(t) = settings_ui::paste_nbt(cx.host) {
            if cx.th.to_tag().0.iter().all(|(k, _)| t.contains(k)) {
                cx.th.from_tag(&t);
                cx.dirty = true;
            }
        }
    }))
    .right();
    view.add(opts).expand_x();
    view.add(settings_widget(th, &th.settings, win)).expand_x();
}
