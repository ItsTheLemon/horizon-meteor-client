//! `commands.commands.NotebotCommand` and `NotebotSongArgumentType`.
use super::{Candidates, Command, Ctx, Custom, Reads, Run, Ty, arg, lit};
use crate::modules::misc::notebot::{self, Notebot, folder};
use crate::modules::misc::notebot_song::{file_name, has_decoder};
use mod_api::ClientHost;
use std::cell::RefCell;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

pub static COMMANDS: &[Command] = &[NOTEBOT];

static SONG: Custom = Custom {
    id: "meteor:notebot_song",
    reads: Reads::Rest,
    parse: |s| Ok(s.to_owned()),
    suggest: |_| {
        let files = std::fs::read_dir(folder()).into_iter().flatten().filter_map(|f| Some(f.ok()?.path()));
        Candidates::Names(files.filter(|p| has_decoder(p)).map(|p| file_name(&p)).collect())
    },
};

const NOTEBOT: Command = Command::new("notebot", "Allows you load notebot files", &[], |b| {
    b.then(lit("help").executes(|_, _| {
        let url = "https://github.com/MeteorDevelopment/meteor-client/wiki/Notebot-Guide";
        let _ = std::process::Command::new("/usr/bin/open").arg(url).spawn();
        Ok(())
    }))
    .then(lit("status").executes(|_, host| {
        with(|n| {
            let status = n.get_status();
            NOTEBOT.info(host, &status);
        })
    }))
    .then(lit("pause").executes(|_, host| with(|n| n.pause(host))))
    .then(lit("resume").executes(|_, host| with(|n| n.pause(host))))
    .then(lit("stop").executes(|_, host| with(|n| n.stop(host))))
    .then(lit("randomsong").executes(|_, host| with(|n| n.play_random_song(host))))
    .then(lit("play").then(arg("song", Ty::Custom(&SONG)).executes(|c, host| {
        let path = song(c)?;
        with(|n| n.load_song(host, &path))
    })))
    .then(lit("preview").then(arg("song", Ty::Custom(&SONG)).executes(|c, host| {
        let path = song(c)?;
        with(|n| n.preview_song(host, &path))
    })))
    .then(
        lit("record")
            .then(lit("start").executes(|_, host| {
                RECORDER.with_borrow_mut(|r| {
                    r.ticks = -1;
                    r.song.clear();
                    r.listening = true;
                });
                NOTEBOT.info(host, "Recording started");
                Ok(())
            }))
            .then(lit("cancel").executes(|_, host| {
                RECORDER.with_borrow_mut(|r| r.listening = false);
                NOTEBOT.info(host, "Recording cancelled");
                Ok(())
            }))
            .then(lit("save").then(arg("name", Ty::Greedy).executes(|c, host| {
                let name = c.str("name");
                let invalid = |path: &str| Err(format!("'{path}' is not a valid path."));
                if name.is_empty() {
                    return invalid(name);
                }
                let folder = normalize(&std::env::current_dir().unwrap_or_default().join(folder()));
                let path = normalize(&folder.join(format!("{name}.txt")));
                if !path.starts_with(&folder) {
                    return invalid(&path.to_string_lossy());
                }
                save_recording(host, &path);
                Ok(())
            }))),
    )
});

fn with(f: impl FnOnce(Rc<Notebot>)) -> Run {
    if let Some(n) = notebot::get() {
        f(n);
    }
    Ok(())
}

fn song(c: &Ctx) -> Result<PathBuf, String> {
    let path = folder().join(c.str("song").trim_start_matches('/'));
    if path.exists() { Ok(path) } else { Err("Invalid song.".to_owned()) }
}

/// `Path.normalize` of an absolute path.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

/// A recorded note: its level and its instrument's ordinal.
type Recorded = (i32, u8);

/// `Int2ObjectOpenHashMap`, for the order a recording is written in.
#[derive(Default)]
struct IntMap {
    /// Per slot, with the key 0 beside them.
    slots: Vec<Option<(i32, Vec<Recorded>)>>,
    zero: Option<Vec<Recorded>>,
    size: usize,
}
impl IntMap {
    fn clear(&mut self) {
        if self.slots.is_empty() {
            self.slots.resize(32, None);
        }
        self.slots.fill(None);
        self.zero = None;
        self.size = 0;
    }
    /// Where the key is, or belongs.
    fn slot(slots: &[Option<(i32, Vec<Recorded>)>], key: i32) -> usize {
        let h = (key as u32).wrapping_mul(0x9E37_79B9);
        let mut i = (h ^ (h >> 16)) as usize & (slots.len() - 1);
        while slots[i].as_ref().is_some_and(|s| s.0 != key) {
            i = (i + 1) & (slots.len() - 1);
        }
        i
    }
    /// `computeIfAbsent(key, new ArrayList<>())`
    fn at(&mut self, key: i32) -> &mut Vec<Recorded> {
        if self.slots.is_empty() {
            self.clear();
        }
        let new = if key == 0 { self.zero.is_none() } else { self.slots[Self::slot(&self.slots, key)].is_none() };
        if new {
            if key == 0 {
                self.zero = Some(Vec::new());
            } else {
                let i = Self::slot(&self.slots, key);
                self.slots[i] = Some((key, Vec::new()));
            }
            self.size += 1;
            if self.size > self.slots.len() / 4 * 3 {
                self.grow();
            }
        }
        if key == 0 {
            self.zero.get_or_insert_default()
        } else {
            let i = Self::slot(&self.slots, key);
            &mut self.slots[i].get_or_insert_with(|| (key, Vec::new())).1
        }
    }
    fn grow(&mut self) {
        let mut slots = vec![None; self.slots.len() * 2];
        for s in std::mem::take(&mut self.slots).into_iter().rev().flatten() {
            let i = Self::slot(&slots, s.0);
            slots[i] = Some(s);
        }
        self.slots = slots;
    }
    /// `int2ObjectEntrySet()`: 0 first, then the slots from the last to the first.
    fn entries(&self) -> impl Iterator<Item = (i32, &Vec<Recorded>)> {
        self.zero.iter().map(|v| (0, v)).chain(self.slots.iter().rev().flatten().map(|(k, v)| (*k, v)))
    }
}

struct Recorder {
    /// On the event bus.
    listening: bool,
    ticks: i32,
    /// tick -> notes
    song: IntMap,
    errors: Vec<String>,
}

thread_local! {
    static RECORDER: RefCell<Recorder> =
        const { RefCell::new(Recorder { listening: false, ticks: -1, song: IntMap { slots: Vec::new(), zero: None, size: 0 }, errors: Vec::new() }) };
}

/// `TickEvent.Post`
pub fn tick_post(host: &mut dyn ClientHost) {
    let errors = RECORDER.with_borrow_mut(|r| {
        if r.listening && r.ticks != -1 {
            r.ticks += 1;
        }
        std::mem::take(&mut r.errors)
    });
    for e in errors {
        NOTEBOT.error(host, &e);
    }
}

pub fn recording() -> bool {
    RECORDER.with_borrow(|r| r.listening)
}

/// `PacketEvent.Receive` of a `ClientboundSoundPacket`.
pub fn sound(id: &str, fixed_range: Option<f32>, pitch: f32) {
    let path = id.split_once(':').map_or(id, |(_, p)| p);
    if !path.contains("note_block") {
        return;
    }
    RECORDER.with_borrow_mut(|r| {
        if !r.listening {
            return;
        }
        if r.ticks == -1 {
            r.ticks = 0;
        }
        let tick = r.ticks;
        r.song.at(tick);
        let range = fixed_range.map_or("Optional.empty".to_owned(), |v| format!("Optional[{v:?}]"));
        let event = format!("SoundEvent[location={id}, fixedRange={range}]");
        match note(path, pitch) {
            Ok(note) => r.song.at(tick).push(note),
            Err(true) => r.errors.push(format!("Error while bruteforcing a note level! Sound: {event} Pitch: {pitch:?}")),
            Err(false) => r.errors.push(format!("Can't find the instrument from sound! Sound: {event}")),
        }
    });
}

/// `getNote`; the error is whether the level is what was not found.
fn note(path: &str, pitch: f32) -> Result<Recorded, bool> {
    let pitch = f64::from(pitch);
    // Bruteforce note level
    let level = (0..25).find(|n| {
        let at = f64::from(2f64.powf(f64::from(n - 12) / 12.0) as f32);
        at - 0.01 < pitch && at + 0.01 > pitch
    });
    let level = level.ok_or(true)?;
    // `getInstrumentFromSound`: the first name in the path, so an iron xylophone is a xylophone and a
    // cow bell a bell
    const NAMES: [&str; 16] = [
        "harp", "basedrum", "snare", "hat", "bass", "flute", "bell", "guitar", "chime", "xylophone", "iron_xylophone",
        "cow_bell", "didgeridoo", "bit", "banjo", "pling",
    ];
    let instrument = NAMES.iter().position(|n| path.contains(n)).ok_or(false)?;
    Ok((level, instrument as u8))
}

fn save_recording(host: &mut dyn ClientHost, path: &Path) {
    let text = RECORDER.with_borrow_mut(|r| {
        r.listening = false;
        (r.song.size != 0).then(|| {
            let mut out = String::new();
            for (tick, notes) in r.song.entries() {
                for (level, instrument) in notes {
                    out.push_str(&format!("{tick}:{level}:{instrument}\n"));
                }
            }
            out
        })
    });
    let Some(text) = text else { return };
    let message = if std::fs::write(path, text).is_ok() { "Song saved." } else { "Couldn't create the file." };
    NOTEBOT.info(host, message);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_from_sounds() {
        assert_eq!(note("block.note_block.harp", 1.0), Ok((12, 0)));
        assert_eq!(note("block.note_block.bass", 0.5), Ok((0, 4)));
        assert_eq!(note("block.note_block.basedrum", 2.0), Ok((24, 1)));
        assert_eq!(note("block.note_block.iron_xylophone", 1.0), Ok((12, 9)));
        assert_eq!(note("block.note_block.cow_bell", 1.0), Ok((12, 6)));
        assert_eq!(note("block.note_block.imitate.zombie", 1.0), Err(false));
        assert_eq!(note("block.note_block.harp", 3.0), Err(true));
    }

    #[test]
    fn paths() {
        assert_eq!(normalize(Path::new("/a/b/./c/../d.txt")), Path::new("/a/b/d.txt"));
        assert!(!normalize(Path::new("/a/b/../../x.txt")).starts_with("/a/b"));
    }

    #[test]
    fn keeps_every_tick_as_it_grows() {
        let mut m = IntMap::default();
        for k in 0..100 {
            m.at(k * 3).push((k, 0));
            m.at(k * 3).push((k, 1));
        }
        assert_eq!((m.size, m.slots.len()), (100, 256));
        let mut all: Vec<(i32, usize)> = m.entries().map(|(k, v)| (k, v.len())).collect();
        assert_eq!(all[0], (0, 2));
        all.sort_unstable();
        assert!(all.iter().enumerate().all(|(i, e)| *e == (i as i32 * 3, 2)));
        m.clear();
        assert_eq!((m.size, m.slots.len(), m.entries().count()), (0, 256, 0));
    }
}
