//! `systems.modules.player.FakePlayer`.
use crate::gui::controls::{button, label, minus};
use crate::gui::widget::{Container, Table, VList, dynamic};
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, int, string};
use crate::{fakeplayer, player_ops};
use mod_api::ClientHost;

#[derive(Clone)]
struct FakePlayer {
    name: Setting<String>,
    copy_inv: Setting<bool>,
    health: Setting<i32>,
}

thread_local! {
    static SETTINGS: std::cell::RefCell<Option<FakePlayer>> = const { std::cell::RefCell::new(None) };
}
/// The name, health and copy-inv settings, for the command.
pub fn values() -> (String, f32, bool) {
    SETTINGS.with_borrow(|s| {
        s.as_ref().map_or_else(|| ("seasnail8169".to_owned(), 20.0, true), |s| (s.name.get(), s.health.get() as f32, s.copy_inv.get()))
    })
}

pub fn register() {
    crate::modules::add(
        Info::new(
            Category::Player,
            "fake-player",
            "Spawns a client-side fake player for testing usages. No need to be active.",
        ),
        |settings: &Settings| {
            let g = settings.default_group();
            let module = FakePlayer {
                name: g.add(string("name", "The name of the fake player.", "seasnail8169")),
                copy_inv: g.add(boolean("copy-inv", "Copies your inventory to the fake player.", true)),
                health: g.add(int("health", "The fake player's default health.", 20).min(1).slider(1, 100)),
            };
            SETTINGS.set(Some(module.clone()));
            module
        },
    );
}

impl Behaviour for FakePlayer {
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        player_ops::soon(fakeplayer::clear);
    }

    fn widget(&self) -> Option<VList> {
        let (name, health, copy_inv) = (self.name.clone(), self.health.clone(), self.copy_inv.clone());
        let table = dynamic(
            || fakeplayer::all().iter().map(|f| f.0.to_string()).collect::<Vec<_>>().join(" "),
            move || {
                let mut t = Table::default();
                for fake in fakeplayer::all() {
                    t.add(label(fake.1.clone()));
                    t.add(minus(move |_, _| {
                        let name = fake.1.clone();
                        player_ops::soon(move || fakeplayer::remove(&name));
                    }))
                    .expand_cell_x()
                    .right();
                    t.row();
                }
                let (name, health, copy_inv) = (name.clone(), health.clone(), copy_inv.clone());
                t.add(button("Spawn", move |_, _| {
                    let (name, health, copy_inv) = (name.get(), health.get() as f32, copy_inv.get());
                    player_ops::soon(move || fakeplayer::add(&name, health, copy_inv));
                }))
                .expand_cell_x()
                .right();
                t.add(button("Clear All", |_, _| player_ops::soon(fakeplayer::clear))).right();
                Box::new(t)
            },
        );
        let mut list = VList::default();
        Container::add(&mut list, table).expand_x();
        Some(list)
    }

    fn info_string(&self) -> Option<String> {
        Some(fakeplayer::count().to_string())
    }
}
