//! `KeyboardHud.fillTable` and `CustomKeySettingScreen`.
use super::Page;
use super::controls::*;
use super::settings_ui::{settings_widget, window_page};
use super::widget::*;
use crate::hud::keyboard::{Key, KeyList};
use crate::settings::*;
use std::rc::Rc;

/// The rows of `custom-keys`, made again when a key comes, goes or is bound anew.
pub fn table(keys: Setting<KeyList>) -> Dynamic {
    let of = keys.clone();
    dynamic(
        move || of.with(|l| l.0.iter().map(|k| format!("{:p}{}\n", Rc::as_ptr(k), k.keybind())).collect()),
        move || Box::new(rows(&keys)),
    )
}

fn rows(keys: &Setting<KeyList>) -> Table {
    let mut t = Table::default();
    for key in keys.get().0 {
        t.add(label("Key").secondary()).expand_widget_x();
        t.add(label(format!("({})", key.keybind()))).expand_widget_x();
        let (list, edited) = (keys.clone(), key.clone());
        t.add(icon_button("edit", "", move |cx, _| {
            let (list, key) = (list.clone(), edited.clone());
            cx.later(move |host| super::open(host, key_page(list, key)));
        }))
        .expand_cell_x();
        let list = keys.clone();
        t.add(minus(move |_, _| {
            let mut all = list.get();
            all.0.retain(|k| !Rc::ptr_eq(k, &key));
            list.set(all);
        }))
        .right();
        t.row();
    }
    if keys.with(|l| !l.0.is_empty()) {
        t.add(separator("")).expand_x();
        t.row();
    }
    let list = keys.clone();
    t.add(button("Add", move |_, _| {
        let mut all = list.get();
        let key = Key::new();
        if let Some(last) = all.0.last() {
            key.x.set(last.x.get() + last.width.get() + 10.0);
            key.y.set(last.y.get());
        }
        all.0.push(Rc::new(key));
        list.set(all);
    }))
    .expand_x();
    let list = keys.clone();
    t.add(icon_button("reset", "Reset", move |_, _| AnySetting::reset(&list)));
    t
}

fn key_page(keys: Setting<KeyList>, key: Rc<Key>) -> Page {
    let settings = Settings::default();
    let g = settings.default_group();
    let (to, from) = (key.clone(), key.clone());
    g.add(
        Def::new("custom-key", "The key to display.", Keybind::key("key.keyboard.space"), Kind::Keybind)
            .on_changed(move |k| to.set_keybind(k.clone()))
            .on_module_activated(move |s| {
                s.set(from.keybind());
            }),
    );
    let (to, from) = (key.clone(), key.clone());
    g.add(
        string("custom-label", "Replace the Key name with custom text.", "")
            .on_changed(move |s| s.clone_into(&mut to.name.borrow_mut()))
            .on_module_activated(move |s| {
                let name = from.name.borrow().clone();
                s.set(name);
            }),
    );
    type Part = fn(&Key) -> &std::cell::Cell<f64>;
    let number = |def: Def<f64>, part: Part| {
        let (to, from, keys) = (key.clone(), key.clone(), keys.clone());
        g.add(
            def.decimal_places(1)
                .on_changed(move |d| {
                    part(&to).set(*d);
                    keys.changed();
                })
                .on_module_activated(move |s| {
                    s.set(part(&from).get());
                }),
        );
    };
    number(double("key-width", "Width of the key.", 60.0).min(20).slider(20, 200), |k| &k.width);
    number(double("key-height", "Height of the key.", 40.0).min(20).slider(20, 200), |k| &k.height);
    number(double("key-x", "X position offset of the key.", 0.0).slider(-200, 200), |k| &k.x);
    number(double("key-y", "Y position offset of the key.", 0.0).slider(-200, 200), |k| &k.y);
    let (to, from) = (key.clone(), key);
    g.add(
        boolean("show-cps", "Show CPS for this key.", false).on_changed(move |b| to.show_cps.set(*b)).on_module_activated(
            move |s| {
                s.set(from.show_cps.get());
            },
        ),
    );
    settings.on_activated();
    window_page("Select Key".to_owned(), move |th, win, view| {
        view.add(settings_widget(th, &settings, win)).expand_x();
    })
}
