//! `utils.entity.fakeplayer.FakePlayerManager`: the fake players of the FakePlayer module and command, by
//! entity id and name. The entity itself is `fakes.rs`. From a screen, go through `player_ops::soon`.
use crate::fakes::{self, Fake};
use std::cell::RefCell;

thread_local! {
    static ENTITIES: RefCell<Vec<(u32, String)>> = const { RefCell::new(Vec::new()) };
}

/// `getFakePlayers()`.
pub fn all() -> Vec<(u32, String)> {
    ENTITIES.with_borrow(Vec::clone)
}

pub fn count() -> usize {
    ENTITIES.with_borrow(Vec::len)
}

/// The first of that name.
pub fn get(name: &str) -> Option<u32> {
    ENTITIES.with_borrow(|l| l.iter().find(|f| f.1 == name).map(|f| f.0))
}

pub fn add(name: &str, health: f32, copy_inv: bool) {
    if let Some(id) = fakes::spawn(name, health, copy_inv, Fake::default()) {
        ENTITIES.with_borrow_mut(|l| l.push((id, name.to_owned())));
    }
}

/// Every one of that name goes, as in Java.
pub fn remove(name: &str) {
    let (gone, kept) = ENTITIES.take().into_iter().partition::<Vec<_>, _>(|f| f.1 == name);
    ENTITIES.set(kept);
    gone.iter().for_each(|f| fakes::despawn(f.0));
}

pub fn clear() {
    ENTITIES.take().iter().for_each(|f| fakes::despawn(f.0));
}
