//! `systems.System`: each system is `meteor-client/<name>.nbt` in the game folder. Systems not
//! ported yet are never written, so existing files for them stay as they are.
pub mod accounts;
pub mod config;
pub mod friends;
pub mod hud;
pub mod macros;
pub mod profiles;
pub mod proxies;
pub mod trackers;
pub mod waypoints;

use crate::nbt::{self, Compound};
use std::path::PathBuf;

pub const FOLDER: &str = "meteor-client";

fn file(name: &str) -> PathBuf {
    PathBuf::from(FOLDER).join(format!("{name}.nbt"))
}

/// A corrupt file is moved aside as `<name>-<time>.backup.nbt`.
pub fn read(name: &str) -> Option<Compound> {
    let path = file(name);
    let bytes = std::fs::read(&path).ok()?;
    let tag = nbt::read(&bytes);
    if tag.is_none() {
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let backup = path.with_file_name(format!("{name}-{time}.backup.nbt"));
        eprintln!("[meteor-client] Error loading {name}. Possibly corrupted? Saved to {}", backup.display());
        let _ = std::fs::rename(&path, &backup);
    }
    tag
}

pub fn write(name: &str, tag: &Compound) {
    let path = file(name);
    let temp = path.with_extension("nbt.tmp");
    let result = std::fs::create_dir_all(path.parent().unwrap_or(std::path::Path::new(FOLDER)))
        .and_then(|()| std::fs::write(&temp, nbt::write(tag)))
        .and_then(|()| std::fs::rename(&temp, &path));
    if let Err(e) = result {
        eprintln!("[meteor-client] Error saving {name}. Possibly corrupted? {e}");
    }
}

/// `Systems.load()`: config first, as every other system reads it.
pub fn load(host: &mut dyn mod_api::ClientHost) {
    config::load();
    crate::modules::load(host);
    friends::load();
    macros::load();
    hud::load();
    profiles::load();
    proxies::load();
    accounts::load();
}

/// `Systems.save()`.
pub fn save() {
    config::save();
    crate::modules::save();
    crate::gui::theme::get().save();
    friends::save();
    macros::save();
    hud::save();
    profiles::save();
    waypoints::save();
    proxies::save();
    accounts::save();
    eprintln!("[meteor-client] Saved {} systems.", 10);
}
