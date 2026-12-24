//! `systems.modules.misc.SoundBlocker`
use crate::module::{Behaviour, Category, Info, Module};
use crate::modules;
use crate::settings::{ListOf, Setting, list};
use mod_api::PlaySoundEvent;
use std::cell::RefCell;
use std::rc::Rc;

struct SoundBlocker;

thread_local! {
    static SOUNDS: RefCell<Option<Setting<Vec<String>>>> = const { RefCell::new(None) };
}

pub fn register() {
    modules::add(Info::new(Category::Misc, "sound-blocker", "Cancels out selected sounds."), |settings| {
        let sounds = settings.default_group().add(list(ListOf::SoundEvent, "sounds", "Sounds to block.", &[]));
        SOUNDS.set(Some(sounds));
        SoundBlocker
    });
}

impl Behaviour for SoundBlocker {}

fn active() -> Option<Rc<Module>> {
    modules::get("sound-blocker").filter(|m| m.active.get())
}

fn listed(id: &str) -> bool {
    SOUNDS.with_borrow(|s| s.as_ref().is_some_and(|s| s.with(|l| l.iter().any(|x| x == id))))
}

/// `shouldBlock`: the sound's path, looked up as Minecraft's.
pub fn should_block(id: &str) -> bool {
    let path = id.split_once(':').map_or(id, |(_, path)| path);
    active().is_some() && listed(&format!("minecraft:{path}"))
}

/// `PlaySoundEvent` as a sound starts, `SoundEngineMixin.onTick` while one plays.
pub fn play_sound(event: &mut PlaySoundEvent<'_>) {
    let id = &event.original.identifier;
    let block = if event.starting {
        active().is_some_and(|m| m.subscribed.get()) && listed(id)
    } else {
        should_block(id)
    };
    if block {
        *event.sound = None;
    }
}
