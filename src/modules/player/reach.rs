//! `systems.modules.player.Reach`.
use crate::gui::widget::VList;
use crate::module::{Behaviour, Category, Info};
use crate::settings::{Setting, Settings, double};
use std::cell::OnceCell;

thread_local! {
    static REACH: OnceCell<[Setting<f64>; 2]> = const { OnceCell::new() };
}

struct Reach;

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "reach", "Gives you super long arms."),
        |settings: &Settings| {
            let g = settings.default_group();
            let block = g.add(
                double("extra-block-reach", "The distance to add to your block reach.", 0.0).slider_max(1),
            );
            let entity = g.add(
                double("extra-entity-reach", "The distance to add to your entity reach.", 0.0).slider_max(1),
            );
            REACH.with(|r| r.set([block, entity]).ok());
            Reach
        },
    );
}

fn extra(which: usize) -> f64 {
    if !crate::modules::is_active("reach") {
        return 0.0;
    }
    REACH.with(|r| r.get().map_or(0.0, |r| r[which].get()))
}

/// What `Player.blockInteractionRange()` / `entityInteractionRange()` return instead.
pub fn block_reach(original: f64) -> f64 {
    (original + extra(0)).max(0.0)
}

pub fn entity_reach(original: f64) -> f64 {
    (original + extra(1)).max(0.0)
}

impl Behaviour for Reach {
    fn widget(&self) -> Option<VList> {
        let mut list = VList::default();
        let note = "Note: on vanilla servers you may give yourself up to 4 blocks of additional reach for specific actions - interacting with block entities (chests, furnaces, etc.) or with vehicles. This does not work on paper servers.";
        let width = crate::gui::window_width() / 3.0;
        crate::gui::widget::Container::add(&mut list, crate::gui::controls::multi_label(note, width)).expand_x();
        Some(list)
    }
}
