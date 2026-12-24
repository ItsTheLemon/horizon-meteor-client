//! `utils.notebot`: songs, their notes and the two decoders (`NBSSongDecoder`, `TextSongDecoder`).
//! Decoding runs on a thread of its own, so what it needs of the module's settings is handed in.
use std::collections::HashMap;
use std::path::Path;

/// `NoteBlockInstrument.name()`, by ordinal: the order is the one of Horizon's `INSTRUMENTS`.
pub const INSTRUMENTS: [&str; 27] = [
    "HARP", "BASEDRUM", "SNARE", "HAT", "BASS", "FLUTE", "BELL", "GUITAR", "CHIME", "XYLOPHONE", "IRON_XYLOPHONE",
    "COW_BELL", "DIDGERIDOO", "BIT", "BANJO", "PLING", "TRUMPET", "TRUMPET_EXPOSED", "TRUMPET_OXIDIZED",
    "TRUMPET_WEATHERED", "ZOMBIE", "SKELETON", "CREEPER", "DRAGON", "WITHER_SKELETON", "PIGLIN", "CUSTOM_HEAD",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    /// The instrument's ordinal; None is `null`.
    pub instrument: Option<u8>,
    pub level: i32,
}

/// The settings of the module a decoder and `fixSong` read.
pub struct Options {
    pub transpose: bool,
    /// `getMappedInstrument` by ordinal; None: the mode is not `ExactInstruments`.
    pub map: Option<Vec<Option<u8>>>,
}

#[derive(Debug)]
pub struct Song {
    notes: HashMap<i32, Vec<Note>>,
    pub last_tick: i32,
    /// `getRequirements()`, in the order the `HashSet` gives them.
    pub requirements: Vec<Note>,
}

impl Song {
    pub fn at(&self, tick: i32) -> Option<&[Note]> {
        self.notes.get(&tick).map(Vec::as_slice)
    }

    fn finish(ticks: Ticks) -> Result<Song, String> {
        let last_tick = ticks.0.iter().map(|t| t.0).max().ok_or("NoSuchElementException")?;
        let mut requirements: Vec<Note> = Vec::new();
        for note in ticks.0.iter().flat_map(|t| &t.1) {
            if !requirements.contains(note) {
                requirements.push(*note);
            }
        }
        // `HashSet` of up to 12, 24 or more notes. An enum's hash is its address, so with instruments
        // Java's order differs from start to start; without them it is this one.
        let table = (requirements.len() * 4).div_ceil(3).next_power_of_two().max(16);
        requirements.sort_by_key(|n| {
            let hash = 31 * (31 + n.instrument.map_or(0, i32::from)) + n.level;
            hash as usize & (table - 1)
        });
        Ok(Song { notes: ticks.0.into_iter().collect(), last_tick, requirements })
    }
}

/// The `Multimap<Integer, Note>` with linked keys.
#[derive(Default)]
struct Ticks(Vec<(i32, Vec<Note>)>, HashMap<i32, usize>);
impl Ticks {
    fn put(&mut self, tick: i32, note: Note) {
        let i = *self.1.entry(tick).or_insert_with(|| {
            self.0.push((tick, Vec::new()));
            self.0.len() - 1
        });
        self.0[i].1.push(note);
    }
}

/// `FilenameUtils.getExtension`
fn extension(name: &str) -> &str {
    name.rsplit_once('.').map_or("", |(_, e)| e)
}
/// `FilenameUtils.getBaseName`
pub fn base_name(path: &Path) -> String {
    let name = file_name(path);
    name.rsplit_once('.').map_or(name.as_str(), |(b, _)| b).to_owned()
}
pub fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
/// `SongDecoders.hasDecoder`
pub fn has_decoder(path: &Path) -> bool {
    matches!(extension(&file_name(path)), "nbs" | "txt")
}

/// `SongDecoders.parse`. `warn` is `notebot.warning`.
pub fn parse(path: &Path, options: &Options, warn: &mut dyn FnMut(String)) -> Result<Song, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut ticks = if extension(&file_name(path)) == "nbs" { nbs(&data)? } else { text(&data, warn)? };
    fix(&mut ticks, options, warn)?;
    Song::finish(ticks)
}

/// `fixSong`
fn fix(ticks: &mut Ticks, options: &Options, warn: &mut dyn FnMut(String)) -> Result<(), String> {
    for (tick, notes) in &mut ticks.0 {
        let mut kept = Vec::with_capacity(notes.len());
        for mut note in notes.drain(..) {
            if !(0..=24).contains(&note.level) {
                if !options.transpose {
                    warn(format!("Note at tick {tick} out of range."));
                    continue;
                }
                note.level = if note.level < 0 { note.level.rem_euclid(12) } else { 12 + (note.level - 1) % 12 + 1 };
            }
            note.instrument = match (&options.map, note.instrument) {
                (Some(map), Some(i)) => {
                    // the note map's settings are looked up by the instrument's ordinal
                    let mapped = map.get(usize::from(i)).ok_or_else(|| format!("IndexOutOfBoundsException: Index {i} out of bounds for length {}", map.len()))?;
                    mapped.or(note.instrument)
                }
                _ => None,
            };
            kept.push(note);
        }
        *notes = kept;
    }
    ticks.0.retain(|t| !t.1.is_empty());
    Ok(())
}

/// `Math.round(double)`, then a cast to int.
fn round(v: f64) -> i32 {
    let floor = v.floor();
    (if v - floor >= 0.5 { floor + 1.0 } else { floor }) as i64 as i32
}

/// `DataInputStream` with the format's little-endian numbers.
struct Input<'a>(&'a [u8]);
impl Input<'_> {
    fn byte(&mut self) -> Result<u8, String> {
        let (first, rest) = self.0.split_first().ok_or("EOFException")?;
        self.0 = rest;
        Ok(*first)
    }
    fn short(&mut self) -> Result<i16, String> {
        Ok(i16::from_le_bytes([self.byte()?, self.byte()?]))
    }
    fn int(&mut self) -> Result<i32, String> {
        Ok(i32::from_le_bytes([self.byte()?, self.byte()?, self.byte()?, self.byte()?]))
    }
    /// `readString`; what the strings say is used nowhere.
    fn skip_string(&mut self) -> Result<(), String> {
        let length = self.int()?;
        let Ok(n) = usize::try_from(length) else {
            return Err(format!("EOFException: Length can't be negative! Length: {length}"));
        };
        if n > self.0.len() {
            return Err(format!(
                "EOFException: Can't read string that is larger than a buffer! Length: {n} Readable Bytes Length: {}",
                self.0.len()
            ));
        }
        self.0 = &self.0[n..];
        Ok(())
    }
}

/// `fromNBSInstrument`
fn nbs_instrument(id: i8) -> Option<u8> {
    const ORDINALS: [u8; 16] = [0, 4, 1, 2, 3, 7, 5, 6, 8, 9, 10, 11, 12, 13, 14, 15];
    ORDINALS.get(usize::try_from(id).ok()?).copied()
}

/// `NBSSongDecoder.parse`
fn nbs(data: &[u8]) -> Result<Ticks, String> {
    /// Magic value (https://opennbs.org/nbs)
    const NOTE_OFFSET: i32 = 33;
    let mut ticks = Ticks::default();
    let mut d = Input(data);
    let mut version = 0;
    if d.short()? == 0 {
        version = d.byte()? as i8;
        d.byte()?; // first custom instrument
        if version >= 3 {
            d.short()?; // length
        }
    }
    d.short()?; // song height
    d.skip_string()?; // title
    d.skip_string()?; // author
    d.skip_string()?; // original author
    d.skip_string()?; // description
    let speed = f32::from(d.short()?) / 100.0;
    d.byte()?; // auto-save
    d.byte()?; // auto-save duration
    d.byte()?; // x/4ths, time signature
    d.int()?; // minutes spent on project
    d.int()?; // left clicks
    d.int()?; // right clicks
    d.int()?; // blocks added
    d.int()?; // blocks removed
    d.skip_string()?; // .mid/.schematic file name
    if version >= 4 {
        d.byte()?; // loop on/off
        d.byte()?; // max loop count
        d.short()?; // loop start tick
    }
    let mut tick = -1.0f64;
    loop {
        let jump = d.short()?; // jumps till next tick
        if jump == 0 {
            break;
        }
        tick += f64::from(f32::from(jump) * (20.0 / speed));
        loop {
            // jumps till next layer
            if d.short()? == 0 {
                break;
            }
            let instrument = d.byte()? as i8;
            let key = d.byte()? as i8;
            if version >= 4 {
                d.byte()?; // velocity
                d.byte()?; // panning
                d.short()?; // pitch
            }
            // Probably a custom instrument. Ignore this note
            let Some(instrument) = nbs_instrument(instrument) else { continue };
            ticks.put(round(tick), Note { instrument: Some(instrument), level: i32::from(key) - NOTE_OFFSET });
        }
    }
    Ok(ticks)
}

/// `TextSongDecoder.parse`
fn text(data: &[u8], warn: &mut dyn FnMut(String)) -> Result<Ticks, String> {
    let data = std::str::from_utf8(data).map_err(|_| "MalformedInputException")?;
    let data = data.replace("\r\n", "\n").replace('\r', "\n");
    let mut ticks = Ticks::default();
    for (number, line) in data.strip_suffix('\n').unwrap_or(&data).split('\n').enumerate() {
        if line.starts_with("// Name: ") || line.starts_with("// Author: ") || line.is_empty() {
            continue;
        }
        // `split` drops the empty parts at the end
        let parts: Vec<&str> = line.trim_end_matches(':').split(':').collect();
        if parts.len() < 2 {
            warn(format!("Malformed line {number}"));
            continue;
        }
        let ints: Result<Vec<i32>, _> = parts.iter().take(3).map(|p| p.parse::<i32>()).collect();
        let Ok(ints) = ints else {
            warn(format!("Invalid character at line {number}"));
            continue;
        };
        let kind = ints.get(2).copied().unwrap_or(0);
        let instrument = u8::try_from(kind).ok().filter(|k| usize::from(*k) < INSTRUMENTS.len()).ok_or_else(|| {
            format!("ArrayIndexOutOfBoundsException: Index {kind} out of bounds for length {}", INSTRUMENTS.len())
        })?;
        ticks.put(ints[0], Note { instrument: Some(instrument), level: ints[1] });
    }
    Ok(ticks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same() -> Options {
        Options { transpose: false, map: Some((0..16).map(Some).collect()) }
    }
    fn load(ticks: Result<Ticks, String>, options: &Options, said: &mut Vec<String>) -> Result<Song, String> {
        let mut ticks = ticks?;
        fix(&mut ticks, options, &mut |w| said.push(w))?;
        Song::finish(ticks)
    }
    fn read(s: &str, options: &Options) -> (Result<Song, String>, Vec<String>) {
        let mut said = Vec::new();
        let ticks = text(s.as_bytes(), &mut |w| said.push(w));
        let song = load(ticks, options, &mut said);
        (song, said)
    }

    #[test]
    fn text_songs() {
        let (song, said) = read("// Name: x\n0:5\n\nnope\n0:6:4\r\n3:x\n7:30\n:5\n9:2:\n", &same());
        let song = song.unwrap();
        assert_eq!(said, ["Malformed line 3", "Invalid character at line 5", "Invalid character at line 7", "Note at tick 7 out of range."]);
        assert_eq!(song.last_tick, 9);
        assert_eq!(song.at(0).unwrap(), [Note { instrument: Some(0), level: 5 }, Note { instrument: Some(4), level: 6 }]);
        assert!(song.at(7).is_none());
        assert!(read("1:1:99", &same()).0.is_err());
        assert!(read("1:1:20", &same()).0.is_err());
        assert!(read("", &same()).0.is_err());
    }

    #[test]
    fn transposes_like_java() {
        for from in -60..90 {
            let mut n: i32 = from;
            if !(0..=24).contains(&n) {
                while n < 0 {
                    n += 12;
                }
                while n > 24 {
                    n -= 12;
                }
            }
            let (song, _) = read(&format!("1:{from}"), &Options { transpose: true, map: None });
            assert_eq!(song.unwrap().at(1).unwrap(), [Note { instrument: None, level: n }], "{from}");
        }
    }

    #[test]
    fn nbs_songs() {
        let mut d: Vec<u8> = vec![0, 0, 4, 16, 9, 0, 1, 0];
        for s in ["title", "a", "", ""] {
            d.extend((s.len() as i32).to_le_bytes());
            d.extend(s.bytes());
        }
        d.extend(1000i16.to_le_bytes());
        d.extend([0; 3]);
        d.extend([0; 20]);
        d.extend([0; 4]);
        d.extend([0; 4]);
        // first tick: two layers, the second of a custom instrument
        d.extend([1, 0, 1, 0, 1, 45, 100, 100, 0, 0, 1, 0, 40, 45, 100, 100, 0, 0, 0, 0]);
        d.extend([3, 0, 1, 0, 0, 57, 100, 100, 0, 0, 0, 0, 0, 0]);
        let song = load(nbs(&d), &same(), &mut Vec::new()).unwrap();
        // 10 ticks a second are 2 game ticks each, from -1 on
        assert_eq!(song.at(1).unwrap(), [Note { instrument: Some(4), level: 12 }]);
        assert_eq!(song.at(7).unwrap(), [Note { instrument: Some(0), level: 24 }]);
        assert_eq!(song.last_tick, 7);
        assert!(nbs(&d[..d.len() - 3]).is_err());
    }

    #[test]
    fn rounds_like_java() {
        assert_eq!([round(-0.5), round(0.5), round(2.4), round(f64::INFINITY), round(f64::NAN)], [0, 1, 2, -1, 0]);
    }
}
