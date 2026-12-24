//! `systems.profiles.Profiles`: `profiles/profiles.nbt` and a folder of system files per profile.
use crate::nbt::{self, Compound, Tag};
use crate::gui::textbox::{file_name_filter, ip_filter};
use crate::settings::*;
use mod_api::ClientHost;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub struct Profile {
    pub settings: Settings,
    pub name: Setting<String>,
    pub load_on_join: Setting<Vec<String>>,
    pub hud: Setting<bool>,
    pub macros: Setting<bool>,
    pub modules: Setting<bool>,
    pub waypoints: Setting<bool>,
}

/// `Utils.fileNameFilter`, and nothing that would leave the profiles folder.
fn safe(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|', '\0'])
}

fn root() -> PathBuf {
    PathBuf::from(super::FOLDER)
}

impl Profile {
    pub fn new() -> Rc<Profile> {
        let settings = Settings::default();
        let g = settings.default_group();
        let save = settings.group("Save");
        let name = g.add(string("name", "The name of the profile.", "").text(|t| t.filter = Some(file_name_filter)));
        let load_on_join = g.add(strings("load-on-join", "Which servers to set this profile as active when joining.", &[]).text(|t| t.filter = Some(ip_filter)));
        let hud = save.add(boolean("hud", "Whether the profile should save hud.", false));
        let macros = save.add(boolean("macros", "Whether the profile should save macros.", false));
        let modules = save.add(boolean("modules", "Whether the profile should save modules.", false));
        let waypoints = save.add(boolean("waypoints", "Whether the profile should save waypoints.", false));
        Rc::new(Profile { settings, name, load_on_join, hud, macros, modules, waypoints })
    }
    fn folder(&self) -> Option<PathBuf> {
        let name = self.name.get();
        safe(&name).then(|| root().join("profiles").join(name))
    }

    /// The folder, as [`super::write`] names files.
    fn inside(&self) -> Option<String> {
        self.folder().map(|_| format!("profiles/{}", self.name.get()))
    }

    pub fn save(&self) {
        let Some(folder) = self.inside() else { return };
        if self.hud.get() {
            super::write(&format!("{folder}/hud"), &super::hud::get().to_tag());
        }
        if self.macros.get() {
            super::write(&format!("{folder}/macros"), &super::macros::to_tag());
        }
        if self.modules.get() {
            super::write(&format!("{folder}/modules"), &crate::modules::to_tag());
        }
        if self.waypoints.get() {
            super::waypoints::save_in(&folder);
        }
    }

    pub fn load(&self, host: &mut dyn ClientHost) {
        let Some(folder) = self.inside() else { return };
        if self.hud.get() {
            if let Some(t) = super::read(&format!("{folder}/hud")) {
                super::hud::get().from_tag(&t);
            }
        }
        if self.macros.get() {
            if let Some(t) = super::read(&format!("{folder}/macros")) {
                super::macros::from_tag(&t);
            }
        }
        if self.modules.get() {
            crate::modules::load_from(host, &folder);
        }
        if self.waypoints.get() {
            super::waypoints::load_from(&folder);
        }
    }

    /// `ExportProfileScreen.exportProfile`: the chosen files in one, by name.
    pub fn export(&self, path: &Path, hud: bool, macros: bool, modules: bool, waypoints: bool) -> Result<(), String> {
        let path = match path.to_str() {
            Some(p) if !p.ends_with(".nbt") => PathBuf::from(format!("{p}.nbt")),
            _ => path.to_owned(),
        };
        let folder = self.folder().ok_or("invalid name")?;
        let mut nbt = Compound::new();
        nbt.put_str("name", self.name.get());
        for entry in std::fs::read_dir(&folder).map_err(|e| e.to_string())?.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let wanted = (name == "hud.nbt" && hud)
                || (name == "macros.nbt" && macros)
                || (name == "modules.nbt" && modules)
                || (name.ends_with(".nbt") && waypoints);
            if wanted {
                let bytes = std::fs::read(entry.path()).map_err(|e| e.to_string())?;
                let tag = nbt::read(&bytes).ok_or_else(|| format!("{name} is not readable"))?;
                nbt.put(&name, Tag::Compound(tag));
            }
        }
        std::fs::write(&path, nbt::write(&nbt)).map_err(|e| e.to_string())
    }
}

/// `ProfilesScreen.importProfile`: the new profile's name.
pub fn import(file: &Path) -> Result<Option<String>, String> {
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    let nbt = nbt::read(&bytes).ok_or("the file is not NBT")?;
    let p = Profile::new();
    let name = match nbt.str_or("name", "") {
        "" => file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        name => name.to_owned(),
    };
    p.name.set(name.clone());
    let folder = p.inside().ok_or("Imported profile does not have a valid location.")?;
    let mut valid = false;
    for (key, tag) in &nbt.0 {
        let (Some(stem), Some(tag)) = (key.strip_suffix(".nbt"), tag.as_compound()) else { continue };
        if stem.contains(['/', '\\', '\0']) {
            continue;
        }
        match stem {
            "hud" => p.hud.set(true),
            "macros" => p.macros.set(true),
            "modules" => p.modules.set(true),
            _ => p.waypoints.set(true),
        };
        valid = true;
        super::write(&format!("{folder}/{stem}"), tag);
    }
    if !valid {
        return Err("Imported file is not a profile.".to_owned());
    }
    PROFILES.with_borrow_mut(|all| all.push(p));
    save();
    Ok(Some(name))
}

/// `onGameJoined`: the profiles that name this server or world.
pub fn game_joined(host: &mut dyn ClientHost) {
    let world = crate::utils::world_name(host);
    for p in all() {
        if p.load_on_join.with(|l| l.contains(&world)) {
            p.load(host);
        }
    }
}

/// `Utils.resolveAddress`.
pub fn resolves(address: &str) -> bool {
    // `parsePort` leaves the last digit out, so a port of one digit counts as none
    let port = address.rsplit_once(':').and_then(|(_, port)| {
        let mut digits = port.chars();
        digits.next_back();
        digits.as_str().parse::<i32>().ok()
    });
    match port {
        None | Some(-1) => resolves_at(address, 25565),
        Some(port) => resolves_at(address.rsplit_once(':').map_or(address, |(host, _)| host), port),
    }
}
pub fn resolves_at(address: &str, port: i32) -> bool {
    use std::net::ToSocketAddrs;
    let Ok(port @ 1..) = u16::try_from(port) else { return false };
    !address.trim().is_empty() && (address, port).to_socket_addrs().is_ok_and(|mut a| a.next().is_some())
}

thread_local! {
    static PROFILES: RefCell<Vec<Rc<Profile>>> = RefCell::default();
}

pub fn all() -> Vec<Rc<Profile>> {
    PROFILES.with_borrow(Clone::clone)
}

/// `EditProfileScreen`'s Create / Save.
pub fn commit(p: &Rc<Profile>, is_new: bool) -> bool {
    if !safe(&p.name.get()) {
        return false;
    }
    if is_new {
        if all().iter().any(|o| o.name.get() == p.name.get()) {
            return false;
        }
    }
    let mut valid = p.load_on_join.get();
    valid.retain(|a| resolves(a));
    p.load_on_join.set(valid);
    if is_new {
        PROFILES.with_borrow_mut(|all| all.push(p.clone()));
        p.save();
    }
    save();
    true
}

/// `Profiles.remove`: the profile and its folder.
pub fn remove(p: &Rc<Profile>) {
    PROFILES.with_borrow_mut(|all| all.retain(|x| !Rc::ptr_eq(x, p)));
    if let Some(folder) = p.folder() {
        if folder.is_dir() {
            if let Err(e) = std::fs::remove_dir_all(&folder) {
                eprintln!("[meteor-client] deleting profile {}: {e}", folder.display());
            }
        }
    }
    save();
}

pub fn to_tag() -> Compound {
    let list = all()
        .iter()
        .map(|p| {
            let mut t = Compound::new();
            t.put("settings", Tag::Compound(p.settings.to_tag()));
            Tag::Compound(t)
        })
        .collect();
    let mut t = Compound::new();
    t.put("profiles", Tag::list(list));
    t
}

pub fn load() {
    from_tag(&super::read("profiles/profiles").unwrap_or_else(Compound::new));
}

pub fn from_tag(tag: &Compound) {
    let mut list: Vec<Rc<Profile>> = Vec::new();
    for t in tag.list("profiles").iter().filter_map(Tag::as_compound) {
        let p = Profile::new();
        p.settings.from_tag(&t.compound("settings"));
        list.push(p);
    }
    // folders that are not listed yet
    for entry in std::fs::read_dir(root().join("profiles")).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !entry.path().is_dir() || list.iter().any(|p| p.name.get().to_lowercase() == name.to_lowercase()) {
            continue;
        }
        let p = Profile::new();
        p.name.set(name);
        let mut any = false;
        for file in std::fs::read_dir(entry.path()).into_iter().flatten().flatten() {
            let flag = match file.file_name().to_string_lossy().as_ref() {
                "hud.nbt" => &p.hud,
                "macros.nbt" => &p.macros,
                "modules.nbt" => &p.modules,
                f if f.ends_with(".nbt") => &p.waypoints,
                _ => continue,
            };
            flag.set(true);
            any = true;
        }
        if any {
            list.push(p);
        }
    }
    PROFILES.set(list);
}
pub fn save() {
    super::write("profiles/profiles", &to_tag());
}
