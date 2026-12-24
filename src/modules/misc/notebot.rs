//! `systems.modules.misc.Notebot`. The command and the song screen use it as well as the module's own
//! events, so everything stands in one shared [`Notebot`].
use super::notebot_song::{self as songs, INSTRUMENTS, Note, Options, Song};
use crate::gui::controls::{self, Face, button};
use crate::gui::font::Writer;
use crate::gui::nametag;
use crate::gui::render::Renderer;
use crate::gui::widget::{Container, Table, VList};
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, ShapeMode, rgba};
use crate::settings::{Setting, SettingColor, Settings, boolean, color, double, int};
use crate::{client, game, interact, rotations, utils};
use mod_api::{BlockMetadata, BlockState, ClientHost, DrawContext, HostBlockStates, SoundPlay, SoundSource};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

type Pos = [i32; 3];

crate::meteor_enum!(enum NotebotMode { AnyInstrument => "AnyInstrument", ExactInstruments => "ExactInstruments" });
crate::meteor_enum!(enum InstrumentDetectMode { BlockState => "BlockState", BelowBlock => "BelowBlock" });
// after `None` the instruments in the order of `NoteBlockInstrument`
crate::meteor_enum!(enum OptionalInstrument {
    None => "None",
    Harp => "Harp",
    Basedrum => "Basedrum",
    Snare => "Snare",
    Hat => "Hat",
    Bass => "Bass",
    Flute => "Flute",
    Bell => "Bell",
    Guitar => "Guitar",
    Chime => "Chime",
    Xylophone => "Xylophone",
    IronXylophone => "IronXylophone",
    CowBell => "CowBell",
    Didgeridoo => "Didgeridoo",
    Bit => "Bit",
    Banjo => "Banjo",
    Pling => "Pling",
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    None,
    LoadingSong,
    SetUp,
    Tune,
    WaitingToCheckNoteblocks,
    Playing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlayingMode {
    None,
    Preview,
    Noteblocks,
}

enum Loading {
    Warning(String),
    Done(Result<Song, String>),
}

/// A `loadingSongFuture`: the thread, and what to say of it.
struct Load {
    id: u32,
    from: Receiver<Loading>,
    base_name: String,
    started: Instant,
    /// The callback: `previewSong`'s or `loadSong`'s.
    preview: bool,
    /// Cancelled or timed out: only the decoder's warnings still come through.
    settled: bool,
}

struct State {
    loads: Vec<Load>,
    /// The id of `loadingSongFuture`.
    loading: Option<u32>,
    next_load: u32,
    /// Loaded song
    song: Option<Rc<Song>>,
    /// Currently used noteblocks by the song
    note_block_positions: Vec<(Note, Pos)>,
    /// Found noteblocks
    scanned: Vec<(Note, Vec<Pos>)>,
    clicked: Vec<Pos>,
    stage: Stage,
    playing_mode: PlayingMode,
    is_playing: bool,
    current_tick: i32,
    ticks: i32,
    any_tuned: bool,
    /// noteblock -> target hits number
    tune_hits: TuneHits,
    wait_ticks: i32,
    /// What the label and the pause button of the settings screen say.
    status: String,
    pause: &'static str,
    /// "Align Center" was pressed.
    align: bool,
}

/// `HashMap<BlockPos, Integer>`, for the order it is walked in.
struct TuneHits {
    entries: Vec<(Pos, i32)>,
    /// Never shrinks.
    table: usize,
}
impl TuneHits {
    fn put(&mut self, pos: Pos, hits: i32) {
        match self.entries.iter_mut().find(|e| e.0 == pos) {
            Some(e) => e.1 = hits,
            None => self.entries.push((pos, hits)),
        }
        while self.entries.len() > self.table / 4 * 3 {
            self.table *= 2;
        }
    }
    fn get(&self, pos: Pos) -> Option<i32> {
        self.entries.iter().find(|e| e.0 == pos).map(|e| e.1)
    }
    fn order(&self) -> Vec<Pos> {
        let mut all: Vec<Pos> = self.entries.iter().map(|e| e.0).collect();
        all.sort_by_key(|&[x, y, z]| {
            // `Vec3i.hashCode`, spread by `HashMap.hash`
            let h = y.wrapping_add(z.wrapping_mul(31)).wrapping_mul(31).wrapping_add(x) as u32;
            (h ^ (h >> 16)) as usize & (self.table - 1)
        });
        all
    }
}

pub struct Notebot {
    tick_delay: Setting<i32>,
    concurrent_tune_blocks: Setting<i32>,
    mode: Setting<NotebotMode>,
    instrument_detect_mode: Setting<InstrumentDetectMode>,
    polyphonic: Setting<bool>,
    auto_rotate: Setting<bool>,
    auto_play: Setting<bool>,
    transpose_out_of_range: Setting<bool>,
    swing_arm: Setting<bool>,
    check_noteblocks_again_delay: Setting<i32>,
    note_map: Vec<Setting<OptionalInstrument>>,
    render_text: Setting<bool>,
    render_boxes: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    untuned_side_color: Setting<SettingColor>,
    untuned_line_color: Setting<SettingColor>,
    tuned_side_color: Setting<SettingColor>,
    tuned_line_color: Setting<SettingColor>,
    tune_hit_side_color: Setting<SettingColor>,
    tune_hit_line_color: Setting<SettingColor>,
    scanned_side_color: Setting<SettingColor>,
    scanned_line_color: Setting<SettingColor>,
    note_text_scale: Setting<f64>,
    show_scanned_noteblocks: Setting<bool>,
    state: RefCell<State>,
}

thread_local! {
    static NOTEBOT: RefCell<Option<Rc<Notebot>>> = const { RefCell::new(None) };
}

/// `Modules.get().get(Notebot.class)`
pub fn get() -> Option<Rc<Notebot>> {
    NOTEBOT.with_borrow(Clone::clone)
}

struct Events(Rc<Notebot>);

pub fn register() {
    crate::modules::add(Info::new(Category::Misc, "notebot", "Plays noteblock nicely"), |settings| {
        let notebot = Rc::new(Notebot::new(settings));
        NOTEBOT.set(Some(notebot.clone()));
        Events(notebot)
    });
}

/// The folder songs are in.
pub fn folder() -> PathBuf {
    Path::new(crate::systems::FOLDER).join("notebot")
}

/// The note block's state at `pos`.
fn note_block(host: &dyn ClientHost, pos: Pos) -> Option<BlockState> {
    let state = host.client_session().client_level()?.block_state(host, pos)?;
    (host.block_states().name(state.block()).ok()? == "minecraft:note_block").then_some(state)
}
/// `state.getValue(NoteBlock.NOTE)`
fn level_of(host: &dyn ClientHost, state: BlockState) -> i32 {
    state.property(&host.block_states(), "note").ok().flatten().and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// `calcNumberOfHits`
fn hits(from: i32, to: i32) -> i32 {
    if from > to { (25 - from) + to } else { to - from }
}

impl Notebot {
    fn new(settings: &Settings) -> Self {
        let sg = settings.default_group();
        let nm = settings.group_expanded("Note Map", false);
        let rg = settings.group_expanded("Render", true);
        let tick_delay = sg.add(int("tick-delay", "The delay when loading a song.", 1).slider(1, 20).min(1));
        let concurrent_tune_blocks = sg.add(
            int(
                "concurrent-tune-blocks",
                "How many noteblocks can be tuned at the same time. On Paper it is recommended to set it to 1 to avoid bugs.",
                1,
            )
            .min(1)
            .slider(1, 20),
        );
        let mode = sg.add(NotebotMode::setting("mode", "Select mode of notebot", NotebotMode::ExactInstruments));
        let instrument_detect_mode = sg.add(InstrumentDetectMode::setting(
            "instrument-detect-mode",
            "Select an instrument detect mode. Can be useful when server has a plugin that modifies noteblock state (e.g ItemsAdder) but noteblock can still play the right note",
            InstrumentDetectMode::BlockState,
        ));
        let polyphonic =
            sg.add(boolean("polyphonic", "Whether or not to allow multiple notes to be played at the same time", true));
        let auto_rotate = sg.add(boolean("auto-rotate", "Should client look at note block when it wants to hit it", true));
        let auto_play = sg.add(boolean("auto-play", "Auto plays random songs", false));
        let transpose_out_of_range = sg.add(boolean("transpose-out-of-range", "Transposes out of range notes", false));
        let swing_arm = sg.add(boolean("swing-arm", "Should swing arm on hit", true));
        let check_noteblocks_again_delay = sg.add(
            int(
                "check-noteblocks-again-delay",
                "How much delay should be between end of tuning and checking again",
                10,
            )
            .min(1)
            .slider(1, 20),
        );
        use OptionalInstrument as O;
        let note_map = [
            O::Harp, O::Basedrum, O::Snare, O::Hat, O::Bass, O::Flute, O::Bell, O::Guitar, O::Chime, O::Xylophone,
            O::IronXylophone, O::CowBell, O::Didgeridoo, O::Bit, O::Banjo, O::Pling,
        ]
        .into_iter()
        .map(|i| {
            let m = mode.clone();
            nm.add(O::setting(i.text(), "", i).visible(move || m.get() == NotebotMode::ExactInstruments))
        })
        .collect();
        let render_text = rg.add(boolean("render-text", "Whether or not to render the text above noteblocks.", true));
        let render_boxes =
            rg.add(boolean("render-boxes", "Whether or not to render the outline around the noteblocks.", true));
        let shape_mode = rg.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both));
        Notebot {
            tick_delay,
            concurrent_tune_blocks,
            mode,
            instrument_detect_mode,
            polyphonic,
            auto_rotate,
            auto_play,
            transpose_out_of_range,
            swing_arm,
            check_noteblocks_again_delay,
            note_map,
            render_text,
            render_boxes,
            shape_mode,
            untuned_side_color: rg.add(color(
                "untuned-side-color",
                "The color of the sides of the untuned blocks being rendered.",
                Color::rgba(204, 0, 0, 10),
            )),
            untuned_line_color: rg.add(color(
                "untuned-line-color",
                "The color of the lines of the untuned blocks being rendered.",
                Color::rgba(204, 0, 0, 255),
            )),
            tuned_side_color: rg.add(color(
                "tuned-side-color",
                "The color of the sides of the tuned blocks being rendered.",
                Color::rgba(0, 204, 0, 10),
            )),
            tuned_line_color: rg.add(color(
                "tuned-line-color",
                "The color of the lines of the tuned blocks being rendered.",
                Color::rgba(0, 204, 0, 255),
            )),
            tune_hit_side_color: rg.add(color(
                "hit-side-color",
                "The color of the sides being rendered on noteblock tune hit.",
                Color::rgba(255, 153, 0, 10),
            )),
            tune_hit_line_color: rg.add(color(
                "hit-line-color",
                "The color of the lines being rendered on noteblock tune hit.",
                Color::rgba(255, 153, 0, 255),
            )),
            scanned_side_color: rg.add(color(
                "scanned-noteblock-side-color",
                "The color of the sides of the scanned noteblocks being rendered.",
                Color::rgba(255, 255, 0, 30),
            )),
            scanned_line_color: rg.add(color(
                "scanned-noteblock-line-color",
                "The color of the lines of the scanned noteblocks being rendered.",
                Color::rgba(255, 255, 0, 255),
            )),
            note_text_scale: rg.add(double("note-text-scale", "The scale.", 1.5).min(0)),
            show_scanned_noteblocks: rg.add(boolean("show-scanned-noteblocks", "Show scanned Noteblocks", false)),
            state: RefCell::new(State {
                loads: Vec::new(),
                loading: None,
                next_load: 0,
                song: None,
                note_block_positions: Vec::new(),
                scanned: Vec::new(),
                clicked: Vec::new(),
                stage: Stage::None,
                playing_mode: PlayingMode::None,
                is_playing: false,
                current_tick: 0,
                ticks: 0,
                any_tuned: false,
                tune_hits: TuneHits { entries: Vec::new(), table: 16 },
                wait_ticks: -1,
                status: String::new(),
                pause: "Resume",
                align: false,
            }),
        }
    }

    fn info(&self, host: &mut dyn ClientHost, message: &str) {
        if let Some(m) = crate::modules::get("notebot") {
            m.info(host, message);
        }
    }
    fn warning(&self, host: &mut dyn ClientHost, message: &str) {
        if let Some(m) = crate::modules::get("notebot") {
            m.warning(host, message);
        }
    }
    fn error(&self, host: &mut dyn ClientHost, message: &str) {
        if let Some(m) = crate::modules::get("notebot") {
            m.error(host, message);
        }
    }

    /// `enable()`
    fn enable(&self, host: &mut dyn ClientHost) {
        if let Some(m) = crate::modules::get("notebot").filter(|m| !m.is_active()) {
            crate::modules::toggle(&m, host);
        }
    }

    fn reset_variables(&self, host: &mut dyn ClientHost) {
        let cancelled = {
            let mut s = self.state.borrow_mut();
            let id = s.loading.take();
            s.loads.iter_mut().find(|l| Some(l.id) == id && !l.settled).map(|l| {
                l.settled = true;
                l.base_name.clone()
            })
        };
        if let Some(name) = cancelled {
            self.error(host, &format!("Loading song '{name}' was cancelled."));
        }
        let mut s = self.state.borrow_mut();
        s.clicked.clear();
        s.tune_hits.entries.clear();
        s.any_tuned = false;
        s.current_tick = 0;
        s.playing_mode = PlayingMode::None;
        s.is_playing = false;
        s.stage = Stage::None;
        s.song = None;
        s.note_block_positions.clear();
    }

    /// Whether there are blocks to draw.
    fn draws(s: &State) -> bool {
        matches!(s.stage, Stage::SetUp | Stage::Tune | Stage::WaitingToCheckNoteblocks) || s.is_playing
    }

    fn tick(&self, host: &mut dyn ClientHost) {
        let stage = {
            let mut s = self.state.borrow_mut();
            s.ticks += 1;
            s.clicked.clear();
            s.stage
        };
        match stage {
            Stage::WaitingToCheckNoteblocks => {
                let over = {
                    let mut s = self.state.borrow_mut();
                    s.wait_ticks -= 1;
                    s.wait_ticks == 0
                };
                if over {
                    self.state.borrow_mut().wait_ticks = -1;
                    self.info(host, "Checking noteblocks again...");
                    self.setup_tune_hits_map(host);
                    self.state.borrow_mut().stage = Stage::Tune;
                }
            }
            Stage::SetUp => {
                self.scan_for_noteblocks(host);
                if self.state.borrow().scanned.is_empty() {
                    self.error(host, "Can't find any nearby noteblock!");
                    self.stop(host);
                    return;
                }
                self.setup_noteblocks_map(host);
                if self.state.borrow().note_block_positions.is_empty() {
                    self.error(host, "Can't find any valid noteblock to play song.");
                    self.stop(host);
                    return;
                }
                self.setup_tune_hits_map(host);
                self.state.borrow_mut().stage = Stage::Tune;
            }
            Stage::Tune => self.tune(host),
            Stage::Playing => {
                let (song, tick, mode) = {
                    let s = self.state.borrow();
                    if !s.is_playing {
                        return;
                    }
                    (s.song.clone(), s.current_tick, s.playing_mode)
                };
                let Some(song) = song else { return };
                if host.local_player().is_none() || tick > song.last_tick {
                    // Stop the song after it is finished
                    self.on_song_end(host);
                    return;
                }
                if let Some(notes) = song.at(tick) {
                    if mode == PlayingMode::Preview {
                        self.on_tick_preview(host, notes);
                    } else if client::instabuild() {
                        self.error(host, "You need to be in survival mode.");
                        self.stop(host);
                        return;
                    } else {
                        self.on_tick_play(host, notes);
                    }
                }
                self.state.borrow_mut().current_tick += 1;
                self.update_status();
            }
            Stage::None | Stage::LoadingSong => {}
        }
    }

    /// Set up a map of noteblocks positions
    fn setup_noteblocks_map(&self, host: &mut dyn ClientHost) {
        let missing = {
            let mut s = self.state.borrow_mut();
            let s = &mut *s;
            s.note_block_positions.clear();
            // Modifiable list of unique notes
            let mut unique = s.song.as_ref().map(|song| song.requirements.clone()).unwrap_or_default();
            // A map with noteblocks that have incorrect note level
            let mut incorrect: Vec<(Option<u8>, Vec<Pos>)> = Vec::new();
            // Check if there are already tuned noteblocks
            for (note, blocks) in &s.scanned {
                let mut blocks = blocks.clone();
                if let Some(i) = unique.iter().position(|n| n == note) {
                    // Add correct noteblock position to a noteBlockPositions
                    s.note_block_positions.push((*note, blocks.remove(0)));
                    unique.remove(i);
                }
                if !blocks.is_empty() {
                    // Add excess noteblocks for mapping process [note -> block pos]
                    match incorrect.iter_mut().find(|i| i.0 == note.instrument) {
                        Some(i) => i.1.extend(blocks),
                        None => incorrect.push((note.instrument, blocks)),
                    }
                }
            }
            // Map [note -> block pos]
            let exact = self.mode.get() == NotebotMode::ExactInstruments;
            for (instrument, positions) in incorrect {
                for pos in positions {
                    let Some(i) = unique.iter().position(|n| !exact || n.instrument == instrument) else { break };
                    s.note_block_positions.push((unique.remove(i), pos));
                }
            }
            unique
        };
        if !missing.is_empty() {
            for note in &missing {
                let instrument = note.instrument.and_then(|i| INSTRUMENTS.get(usize::from(i))).unwrap_or(&"null");
                self.warning(host, &format!("Missing note: {instrument}, {}", note.level));
            }
            self.warning(host, &format!("{} missing notes!", missing.len()));
        }
    }

    /// Set up a tune hits map which tells how many times player needs to
    /// hit noteblock to obtain desired note level
    fn setup_tune_hits_map(&self, host: &dyn ClientHost) {
        let mut s = self.state.borrow_mut();
        let s = &mut *s;
        s.tune_hits.entries.clear();
        for (note, pos) in &s.note_block_positions {
            let Some(state) = note_block(host, *pos) else { continue };
            let current = level_of(host, state);
            if note.level != current {
                s.tune_hits.put(*pos, hits(current, note.level));
            }
        }
    }

    /// Gets status for GUI
    pub fn get_status(&self) -> String {
        if !crate::modules::is_active("notebot") {
            return "Module disabled.".to_owned();
        }
        let s = self.state.borrow();
        let Some(song) = &s.song else { return "No song loaded.".to_owned() };
        if s.is_playing {
            return format!("Playing song. {}/{}", s.current_tick, song.last_tick);
        }
        match s.stage {
            Stage::Playing => "Ready to play.".to_owned(),
            Stage::SetUp | Stage::Tune | Stage::WaitingToCheckNoteblocks => "Setting up the noteblocks.".to_owned(),
            stage => format!("Stage: {stage:?}."),
        }
    }

    pub fn update_status(&self) {
        let status = self.get_status();
        self.state.borrow_mut().status = status;
    }

    /// Plays a song after loading and tuning
    fn play(&self, host: &mut dyn ClientHost) {
        if host.local_player().is_none() {
            return;
        }
        let (stage, mode) = {
            let s = self.state.borrow();
            (s.stage, s.playing_mode)
        };
        if mode != PlayingMode::Preview && client::instabuild() {
            self.error(host, "You need to be in survival mode.");
        } else if stage == Stage::Playing {
            self.state.borrow_mut().is_playing = true;
            self.info(host, "Playing.");
        } else {
            self.error(host, "No song loaded.");
        }
    }

    pub fn pause(&self, host: &mut dyn ClientHost) {
        self.enable(host);
        let playing = self.state.borrow().is_playing;
        self.info(host, if playing { "Pausing." } else { "Resuming." });
        self.state.borrow_mut().is_playing = !playing;
    }

    pub fn stop(&self, host: &mut dyn ClientHost) {
        self.info(host, "Stopping.");
        self.disable_notebot(host);
        self.update_status();
    }

    fn on_song_end(&self, host: &mut dyn ClientHost) {
        let preview = self.state.borrow().playing_mode == PlayingMode::Preview;
        if self.auto_play.get() && !preview {
            self.play_random_song(host);
        } else {
            self.stop(host);
        }
    }

    /// Java draws files until one has a decoder: one of those that have, each as likely. (With none
    /// at all Java fails with an exception.)
    pub fn play_random_song(&self, host: &mut dyn ClientHost) {
        let Ok(files) = std::fs::read_dir(folder()) else { return };
        let files: Vec<PathBuf> = files.filter_map(|f| Some(f.ok()?.path())).filter(|p| songs::has_decoder(p)).collect();
        if let Some(song) = files.get((utils::random() * files.len() as f64) as usize) {
            self.load_song(host, song);
        }
    }

    fn disable_notebot(&self, host: &mut dyn ClientHost) {
        self.reset_variables(host);
        self.enable(host);
    }

    /// Loads and plays song
    pub fn load_song(&self, host: &mut dyn ClientHost, file: &Path) {
        self.enable(host);
        self.reset_variables(host);
        self.state.borrow_mut().playing_mode = PlayingMode::Noteblocks;
        if !self.load_file_to_map(host, file, false) {
            self.on_song_end(host);
            return;
        }
        self.update_status();
    }

    /// Loads and previews the song
    pub fn preview_song(&self, host: &mut dyn ClientHost, file: &Path) {
        self.enable(host);
        self.reset_variables(host);
        self.state.borrow_mut().playing_mode = PlayingMode::Preview;
        self.load_file_to_map(host, file, true);
        self.update_status();
    }

    fn load_file_to_map(&self, host: &mut dyn ClientHost, file: &Path, preview: bool) -> bool {
        if !file.is_file() {
            self.error(host, "File not found");
            return false;
        }
        if !songs::has_decoder(file) {
            self.error(host, "File is in wrong format. Decoder not found.");
            return false;
        }
        let base_name = songs::base_name(file);
        self.info(host, &format!("Loading song \"{base_name}\"."));

        // Start loading song
        let exact = self.mode.get() == NotebotMode::ExactInstruments;
        let options = Options {
            transpose: self.transpose_out_of_range.get(),
            map: exact.then(|| self.note_map.iter().map(|s| (s.get() as u8).checked_sub(1)).collect()),
        };
        let (tx, from) = channel();
        let path = file.to_owned();
        std::thread::spawn(move || {
            let song = songs::parse(&path, &options, &mut |w| {
                let _ = tx.send(Loading::Warning(w));
            });
            let _ = tx.send(Loading::Done(song));
        });
        let mut s = self.state.borrow_mut();
        s.next_load += 1;
        let id = s.next_load;
        s.loading = Some(id);
        s.loads.push(Load { id, from, base_name, started: Instant::now(), preview, settled: false });
        s.stage = Stage::LoadingSong;
        true
    }

    /// What the loading threads have said since the last frame.
    fn poll(&self, host: &mut dyn ClientHost) {
        enum Said {
            Warning(String),
            Done(String, Duration, bool, Option<Result<Song, String>>),
        }
        let said = {
            let mut s = self.state.borrow_mut();
            if s.loads.is_empty() {
                return;
            }
            let mut said = Vec::new();
            s.loads.retain_mut(|l| {
                loop {
                    let result = match l.from.try_recv() {
                        Ok(Loading::Warning(w)) => {
                            said.push(Said::Warning(w));
                            continue;
                        }
                        Ok(Loading::Done(song)) => Some(song),
                        Err(TryRecvError::Disconnected) => Some(Err("the decoder stopped".to_owned())),
                        Err(TryRecvError::Empty) => None,
                    };
                    let finished = result.is_some();
                    let took = l.started.elapsed();
                    if !l.settled && (finished || took >= Duration::from_secs(60)) {
                        l.settled = true;
                        said.push(Said::Done(l.base_name.clone(), took, l.preview, result));
                    }
                    return !finished;
                }
            });
            said
        };
        for s in said {
            match s {
                Said::Warning(w) => self.warning(host, &w),
                Said::Done(name, took, preview, Some(Ok(song))) => {
                    self.state.borrow_mut().song = Some(Rc::new(song));
                    self.info(
                        host,
                        &format!("Song '{name}' has been loaded to the memory! Took {}ms", took.as_millis()),
                    );
                    if preview {
                        self.state.borrow_mut().stage = Stage::Playing;
                        self.play(host);
                    } else {
                        self.state.borrow_mut().stage = Stage::SetUp;
                    }
                }
                Said::Done(name, _, _, Some(Err(e))) => {
                    self.error(
                        host,
                        &format!("An error occurred while loading song '{name}'. See the logs for more details"),
                    );
                    eprintln!("[meteor-client] An error occurred while loading song '{name}': {e}");
                    self.on_song_end(host);
                }
                // Song is null only when it times out
                Said::Done(name, _, _, None) => {
                    self.error(host, &format!("Loading song '{name}' timed out."));
                    self.on_song_end(host);
                }
            }
        }
    }

    /// Scans noteblocks nearby and adds them to the map
    fn scan_for_noteblocks(&self, host: &dyn ClientHost) {
        let Some((at, eye_height)) = interact::eye(host) else { return };
        let Some(level) = host.client_session().client_level() else { return };
        let range = interact::block_reach(host);
        let eye = [at[0], at[1] + eye_height, at[2]];
        let feet = at.map(|c| c.floor() as i32);
        let (min, max) = ((-range) as i32 - 2, range as i32 + 2);
        let exact = self.mode.get() == NotebotMode::ExactInstruments;
        let mut scanned: Vec<(Note, Vec<Pos>)> = Vec::new();
        // Scan for noteblocks horizontally
        for y in min..max {
            for x in min..max {
                for z in min..max {
                    let pos = [feet[0] + x, feet[1] + y + 1, feet[2] + z];
                    let Some(state) = note_block(host, pos) else { continue };
                    // `isWithinBlockInteractionRange(pos, 1)`
                    let d: f64 = (0..3)
                        .map(|i| {
                            let low = f64::from(pos[i]);
                            (low - eye[i]).max(eye[i] - (low + 1.0)).max(0.0).powi(2)
                        })
                        .sum();
                    if d >= (range + 1.0) * (range + 1.0) {
                        continue;
                    }
                    // `isValidScanSpot`
                    let above = level.block_state(host, [pos[0], pos[1] + 1, pos[2]]);
                    let states = host.block_states();
                    let air = above.is_none_or(|a| {
                        matches!(states.name(a.block()), Ok("minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"))
                    });
                    if !air {
                        continue;
                    }
                    let instrument = exact.then(|| match self.instrument_detect_mode.get() {
                        InstrumentDetectMode::BlockState => {
                            let name = state.property(&states, "instrument").ok().flatten().unwrap_or("harp");
                            INSTRUMENTS.iter().position(|i| i.eq_ignore_ascii_case(name)).unwrap_or(0) as u8
                        }
                        InstrumentDetectMode::BelowBlock => client::instrument([pos[0], pos[1] - 1, pos[2]]),
                    });
                    let note = Note { instrument, level: level_of(host, state) };
                    match scanned.iter_mut().find(|s| s.0 == note) {
                        Some(s) => s.1.push(pos),
                        None => scanned.push((note, vec![pos])),
                    }
                }
            }
        }
        self.state.borrow_mut().scanned = scanned;
    }

    fn on_tick_preview(&self, host: &mut dyn ClientHost, notes: &[Note]) {
        let Some(at) = utils::player_entity(host).and_then(|p| p.position(host)) else { return };
        for note in notes {
            let instrument = match self.mode.get() {
                NotebotMode::ExactInstruments => note.instrument.map_or(0, usize::from),
                NotebotMode::AnyInstrument => 0,
            };
            let name = format!("minecraft:block.note_block.{}", INSTRUMENTS[instrument].to_ascii_lowercase());
            let mut sound = SoundPlay::at(&name, SoundSource::Players, at);
            sound.volume = 2.0;
            sound.pitch = 2f64.powf(f64::from(note.level - 12) / 12.0) as f32;
            host.play_local_sound(&sound, 0);
        }
    }

    /// Tunes noteblocks. This method is called per tick.
    fn tune(&self, host: &mut dyn ClientHost) {
        let (done, tuned, ticks) = {
            let s = self.state.borrow();
            (s.tune_hits.entries.is_empty(), s.any_tuned, s.ticks)
        };
        if done {
            if tuned {
                {
                    let mut s = self.state.borrow_mut();
                    s.any_tuned = false;
                    s.wait_ticks = self.check_noteblocks_again_delay.get();
                    s.stage = Stage::WaitingToCheckNoteblocks;
                }
                self.info(host, "Delaying check for noteblocks");
            } else {
                self.state.borrow_mut().stage = Stage::Playing;
                self.info(host, "Loading done.");
                self.play(host);
            }
            return;
        }
        if ticks < self.tick_delay.get() {
            return;
        }
        self.tune_blocks(host);
        self.state.borrow_mut().ticks = 0;
    }

    fn tune_blocks(&self, host: &mut dyn ClientHost) {
        if self.swing_arm.get() {
            game::interact_swing(false, game::SwingMode::Both);
        }
        let concurrent = self.concurrent_tune_blocks.get().max(1) as usize;
        let order = self.state.borrow().tune_hits.order();
        for pos in order.into_iter().take(concurrent) {
            if self.auto_rotate.get() {
                if let Some((yaw, pitch)) = interact::angles_to(host, pos) {
                    rotations::rotate_then(yaw, pitch, 100, move |_| {
                        if let Some(notebot) = get() {
                            notebot.tune_noteblock_with_packets(pos);
                        }
                    });
                }
            } else {
                self.tune_noteblock_with_packets(pos);
            }
            let mut s = self.state.borrow_mut();
            s.clicked.push(pos);
            for e in &mut s.tune_hits.entries {
                if e.0 == pos {
                    e.1 -= 1;
                }
            }
            s.tune_hits.entries.retain(|e| e.0 != pos || e.1 != 0);
        }
    }

    fn tune_noteblock_with_packets(&self, pos: Pos) {
        // We don't need to raycast here. Server handles this packet fine
        interact::use_packet(pos, [0, -1, 0], [0.5; 3]);
        self.state.borrow_mut().any_tuned = true;
    }

    fn on_tick_play(&self, host: &mut dyn ClientHost, notes: &[Note]) {
        let Some(first) = notes.first() else { return };
        let position = |note: &Note| self.state.borrow().note_block_positions.iter().find(|p| p.0 == *note).map(|p| p.1);
        // Rotate player's head
        if self.auto_rotate.get() {
            if let Some((yaw, pitch)) = position(first).and_then(|pos| interact::angles_to(host, pos)) {
                rotations::rotate(yaw, pitch, 0);
            }
        }
        // Swing arm
        if self.swing_arm.get() {
            game::attack_swing(false, game::SwingMode::Both);
        }
        // Play notes; Java does the same whether `polyphonic` is on or not
        let _ = self.polyphonic.get();
        for note in notes {
            let Some(pos) = position(note) else { return };
            interact::destroy_action(pos, [0, -1, 0], 0);
        }
    }
}

/// `TickEvent.Pre`, whether the module is on or not: `Align Center` moves the player.
pub fn tick(host: &dyn ClientHost) {
    let Some(notebot) = get() else { return };
    if std::mem::take(&mut notebot.state.borrow_mut().align) {
        if let Some(at) = utils::player_entity(host).and_then(|p| p.position(host)) {
            client::set_position([at[0].floor() + 0.5, at[1], at[2].floor() + 0.5]);
        }
    }
}

/// After every frame.
pub fn frame(host: &mut dyn ClientHost) {
    if let Some(notebot) = get() {
        notebot.poll(host);
    }
}

impl Behaviour for Events {
    fn info_string(&self) -> Option<String> {
        let s = self.0.state.borrow();
        Some(if s.stage == Stage::None { "None".to_owned() } else { format!("{:?} | {:?}", s.playing_mode, s.stage) })
    }

    fn on_activate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.0.state.borrow_mut().ticks = 0;
        self.0.reset_variables(host);
    }

    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.0.tick(host);
    }

    fn render_3d(&mut self, _: &Module, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let n = &*self.0;
        let s = n.state.borrow();
        if !n.render_boxes.get() || !Notebot::draws(&s) {
            return;
        }
        let mut r = Renderer3D::default();
        let mut block = |pos: Pos, side: SettingColor, line: SettingColor| {
            let a = pos.map(f64::from);
            r.boxed(a, a.map(|c| c + 1.0), side, line, n.shape_mode.get(), 0);
        };
        if n.show_scanned_noteblocks.get() {
            for pos in s.scanned.iter().flat_map(|e| &e.1) {
                block(*pos, n.scanned_side_color.get(), n.scanned_line_color.get());
            }
        } else {
            for (note, pos) in &s.note_block_positions {
                let Some(state) = note_block(host, *pos) else { continue };
                // Render boxes around noteblocks in use
                let (side, line) = if s.clicked.contains(pos) {
                    (&n.tune_hit_side_color, &n.tune_hit_line_color)
                } else if note.level == level_of(host, state) {
                    (&n.tuned_side_color, &n.tuned_line_color)
                } else {
                    (&n.untuned_side_color, &n.untuned_line_color)
                };
                block(*pos, side.get(), line.get());
            }
        }
        r.flush(&mut *event.draw);
    }

    fn render_2d(&mut self, _: &Module, host: &dyn ClientHost, draw: &mut dyn DrawContext) {
        let n = &*self.0;
        let s = n.state.borrow();
        if !n.render_text.get() || !Notebot::draws(&s) {
            return;
        }
        let Some(camera) = host.camera() else { return };
        let window = utils::window(host);
        let mut r = Renderer::new();
        for (_, pos) in &s.note_block_positions {
            let Some(state) = note_block(host, *pos) else { continue };
            let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1] + 1), f64::from(pos[2]) + 0.5];
            // Render level text logic
            let level = level_of(host, state).to_string();
            let hits = s.tune_hits.get(*pos).map(|h| format!(" -{h}"));
            let Some((at, scale)) = nametag::to_2d(&camera, window, at, n.note_text_scale.get(), true) else { continue };
            let text = Writer::begin_big(1.0);
            let mut x = text.width(&level, false) / 2.0;
            if let Some(hits) = &hits {
                x += text.width(hits, false) / 2.0;
            }
            nametag::around(&mut r, at, scale, |r| {
                let end = text.render(r, &level, -x, 0.0, rgba(0, 255, 0, 255), false);
                if let Some(hits) = &hits {
                    text.render(r, hits, end, 0.0, rgba(255, 0, 0, 255), false);
                }
            });
        }
        r.finish(draw, host, crate::gui::gui_scale(host));
    }

    fn widget(&self) -> Option<VList> {
        let n = &self.0;
        let mut table = Table::default();

        // Open Song GUI
        let mut open = button("Open Song GUI", |cx, _| cx.later(|host| crate::gui::open(host, crate::gui::notebot_screen::page())));
        open.base.min_width = 100.0;
        table.add(open).expand_x();
        table.row();

        // Align Center
        let me = n.clone();
        let mut align = button("Align Center", move |_, _| me.state.borrow_mut().align = true);
        align.base.min_width = 100.0;
        table.add(align).expand_x();
        table.row();

        // Label
        n.update_status();
        let me = n.clone();
        let mut status = controls::label("");
        status.text = Box::new(move || me.state.borrow().status.clone());
        table.add(status).expand_cell_x();

        // Pause
        let text = |playing: bool| if playing { "Pause" } else { "Resume" };
        {
            let mut s = n.state.borrow_mut();
            s.pause = text(s.is_playing);
        }
        let me = n.clone();
        let mut pause = button("", move |cx, _| {
            let me = me.clone();
            cx.later(move |host| {
                me.pause(host);
                {
                    let mut s = me.state.borrow_mut();
                    s.pause = text(s.is_playing);
                }
                me.update_status();
            });
        });
        let me = n.clone();
        pause.face = Face::Text(Box::new(move || me.state.borrow().pause.to_owned()));
        table.add(pause).right();

        // Stop
        let me = n.clone();
        let stop = button("Stop", move |cx, _| {
            let me = me.clone();
            cx.later(move |host| me.stop(host));
        });
        table.add(stop).right();

        let mut list = VList::default();
        list.add(table).expand_x();
        Some(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_wrap() {
        assert_eq!([hits(0, 24), hits(24, 0), hits(5, 5), hits(10, 3)], [24, 1, 0, 18]);
    }

    #[test]
    fn walks_like_a_hash_map() {
        let mut t = TuneHits { entries: Vec::new(), table: 16 };
        // hashes 15, 16 and 1: buckets 15, 0 and 1
        for x in [15, 16, 1] {
            t.put([x, 0, 0], 1);
        }
        assert_eq!(t.order(), [[16, 0, 0], [1, 0, 0], [15, 0, 0]]);
        // the thirteenth doubles the table
        for x in 2..12 {
            t.put([x, 0, 0], 1);
        }
        assert_eq!(t.table, 32);
        assert_eq!(t.order().last(), Some(&[16, 0, 0]));
        t.entries.clear();
        assert_eq!(t.table, 32);
    }
}
