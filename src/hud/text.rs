//! `systems.hud.elements.TextHud and MeteorTextHud`.
use super::renderer::{GRAY, HudRenderer, WHITE};
use crate::renderer::Color;
use crate::settings::{Setting, SettingColor, Settings, boolean, color, double, int, string};
use crate::starscript::meteor;
use crate::starscript::{Script, Section, parse};
use crate::systems::hud::{self, Behaviour, Info, Late, Place, in_editor};
use std::cell::Cell;
use std::rc::Rc;

crate::meteor_enum!(
    pub enum Shown { Always => "Always", WhenTrue => "When True", WhenFalse => "When False" }
);
struct Set {
    text: Setting<String>,
    update_delay: Setting<i32>,
    shadow: Setting<bool>,
    border: Setting<i32>,
    shown: Setting<Shown>,
    condition: Setting<String>,
    custom_scale: Setting<bool>,
    scale: Setting<f64>,
    background: Setting<bool>,
    background_color: Setting<SettingColor>,
}

fn set(settings: &Settings, recompile: &Late, resize: &Late, timer: &Rc<Cell<i32>>, original: &Rc<Cell<[f64; 2]>>, place: &Rc<Place>) -> Set {
    let g_general = settings.default_group();
    let g_shown = settings.group("Shown");
    let g_scale = settings.group("Scale");
    let g_background = settings.group("Background");
    let text = g_general.add(string("text", "Text to display with Starscript.", "Meteor Client").text(|t| t.wide = true).starscript().on_changed({ let changed = recompile.clone(); move |_| changed.call() }));
    let update_delay = g_general.add(int("update-delay", "Update delay in ticks", 4).min(0).on_changed({ let timer = timer.clone(); move |v| timer.set(timer.get().min(*v)) }));
    let shadow = g_general.add(boolean("shadow", "Renders shadow behind text.", true).on_changed({ let changed = resize.clone(); move |_| changed.call() }));
    let border = g_general.add(int("border", "How much space to add around the text.", 0).on_changed({ let (size, place) = (original.clone(), place.clone()); move |v| place.set_size(size.get()[0] + f64::from(v * 2), size.get()[1] + f64::from(v * 2)) }));
    let shown = g_shown.add(Shown::setting("shown", "When this text element is shown.", Shown::Always).on_changed({ let changed = recompile.clone(); move |_| changed.call() }));
    let condition = g_shown.add(string("condition", "Condition to check when shown is not Always.", "").starscript().visible({ let shown = shown.clone(); move || shown.get() != Shown::Always }).on_changed({ let changed = recompile.clone(); move |_| changed.call() }));
    let custom_scale = g_scale.add(boolean("custom-scale", "Applies a custom scale to this hud element.", false).on_changed({ let changed = resize.clone(); move |_| changed.call() }));
    let scale = g_scale.add(double("scale", "Custom scale.", 1.0).visible({ let custom_scale = custom_scale.clone(); move || custom_scale.get() }).min(0.5).slider(0.5, 3).on_changed({ let changed = resize.clone(); move |_| changed.call() }));
    let background = g_background.add(boolean("background", "Displays background.", false));
    let background_color = g_background.add(color("background-color", "Color used for the background.", SettingColor::rgba(25, 25, 25, 50)).visible({ let background = background.clone(); move || background.get() }));
    Set { text, update_delay, shadow, border, shown, condition, custom_scale, scale, background, background_color }
}

struct Text {
    set: Set,
    place: Rc<Place>,
    original: Rc<Cell<[f64; 2]>>,
    needs_compile: Rc<Cell<bool>>,
    first_tick: Rc<Cell<bool>>,
    recalculate: Rc<Cell<bool>>,
    timer: Rc<Cell<i32>>,
    script: Option<Rc<Script>>,
    condition: Option<Rc<Script>>,
    section: Option<Vec<Section>>,
    empty: bool,
    visible: bool,
}

/// `TextHud.getSectionColor`.
pub fn section_color(i: i32) -> Color {
    let colors = hud::get().text_colors.get();
    usize::try_from(i).ok().and_then(|i| colors.get(i).copied()).unwrap_or(WHITE)
}

impl Text {
    fn scale(&self) -> f64 {
        if self.set.custom_scale.get() { self.set.scale.get() } else { hud::get().text_scale.get() }
    }
    fn set_size(&self, width: f64, height: f64) {
        self.original.set([width, height]);
        let border = self.set.border.get() as f64 * 2.0;
        self.place.set_size(width + border, height + border);
    }
    fn calculate_size(&mut self, r: &HudRenderer) {
        let (shadow, scale) = (self.set.shadow.get(), self.scale());
        let text: String = self.section.iter().flatten().map(|s| s.text.as_str()).collect();
        let width = if text.trim().is_empty() { 0.0 } else { r.text_width(&text, shadow, scale) };
        self.empty = width == 0.0;
        self.set_size(if self.empty { 100.0 } else { width }, r.text_height(shadow, scale));
    }
    fn run_tick(&mut self, r: &HudRenderer) {
        let shown = self.set.shown.get();
        if self.needs_compile.replace(false) {
            let parsed = self.set.text.with(|t| parse(t));
            if let Some(e) = parsed.errors.first() {
                self.script = None;
                self.section = Some(vec![Section { index: 0, text: e.to_string() }]);
                self.calculate_size(r);
            } else {
                self.script = Some(Rc::new(crate::starscript::compile(&parsed)));
            }
            if shown != Shown::Always {
                self.condition = self.set.condition.with(|t| compile_quietly(t));
            }
        }
        if let Some(script) = &self.script {
            self.section = Some(match meteor::try_sections(r.host, script) {
                Ok(s) => s,
                Err(message) => vec![Section { index: 0, text: message }],
            });
            self.calculate_size(r);
        }
        if let (true, Some(condition)) = (shown != Shown::Always, &self.condition) {
            self.visible = meteor::run(r.host, condition, "TextHud").is_some_and(|text| {
                text.eq_ignore_ascii_case(if shown == Shown::WhenTrue { "true" } else { "false" })
            });
        }
        self.first_tick.set(false);
    }
}

/// `Compiler.compile(Parser.parse(..))` whatever the errors: what did parse runs.
fn compile_quietly(source: &str) -> Option<Rc<Script>> {
    Some(Rc::new(crate::starscript::compile(&parse(source))))
}

impl Behaviour for Text {
    fn tick(&mut self, r: &HudRenderer) {
        if self.recalculate.replace(false) {
            self.calculate_size(r);
        }
        if self.timer.get() <= 0 {
            self.run_tick(r);
            self.timer.set(self.set.update_delay.get());
        } else {
            self.timer.set(self.timer.get() - 1);
        }
    }
    fn render(&mut self, r: &mut HudRenderer) {
        if self.first_tick.get() {
            self.run_tick(r);
        }
        let [x, y, w, h] = self.place.rect();
        let visible = self.set.shown.get() == Shown::Always || self.visible;
        if (self.empty || !visible) && in_editor() {
            r.line(x, y, x + w, y + h, GRAY);
            r.line(x, y + h, x + w, y, GRAY);
        }
        let Some(sections) = self.section.as_ref().filter(|_| visible) else { return };
        let border = self.set.border.get() as f64;
        let mut at = x + border;
        for s in sections {
            at = r.text(&s.text, at, y + border, section_color(s.index), self.set.shadow.get(), self.scale());
        }
        if self.set.background.get() {
            r.quad(x, y, w, h, self.set.background_color.get());
        }
    }
    fn font_changed(&mut self) {
        self.recalculate.set(true);
    }
}

fn create(settings: &Settings, place: &Rc<Place>) -> Box<dyn Behaviour> {
    let (recompile, resize) = (Late::default(), Late::default());
    let (timer, original) = (Rc::new(Cell::new(0)), Rc::new(Cell::new([0.0; 2])));
    let set = set(settings, &recompile, &resize, &timer, &original, place);
    let [needs_compile, first_tick, recalculate] = [true, true, false].map(|v| Rc::new(Cell::new(v)));
    let (n, f, s) = (needs_compile.clone(), first_tick.clone(), recalculate.clone());
    recompile.set(move || {
        f.set(true);
        n.set(true);
    });
    resize.set(move || s.set(true));
    Box::new(Text {
        set,
        place: place.clone(),
        original,
        needs_compile,
        first_tick,
        recalculate,
        timer,
        script: None,
        condition: None,
        section: None,
        empty: false,
        visible: false,
    })
}

/// `MeteorTextHud.INFO` with its presets; -1 leaves the update delay as it is.
pub fn info() -> Info {
    let mut info = Info::new("text", "Displays arbitrary text with Starscript.", create);
    for (title, text, delay) in PRESETS {
        info.preset(title, move |settings| {
            let any = |name| settings.get(name);
            if let Some(s) = any("text").filter(|_| !text.is_empty()) {
                s.as_any().downcast_ref::<Setting<String>>().map(|s| s.set((*text).to_owned()));
            }
            if let Some(s) = any("update-delay").filter(|_| *delay != -1) {
                s.as_any().downcast_ref::<Setting<i32>>().map(|s| s.set(*delay));
            }
        });
    }
    info
}

const PRESETS: &[(&str, &str, i32)] = &[
    ("Empty", "", -1),
    ("FPS", "FPS: #1{fps}", 0),
    ("TPS", "TPS: #1{round(server.tps, 1)}", -1),
    ("Ping", "Ping: #1{ping}", -1),
    ("Speed", "Speed: #1{round(player.speed, 1)}", 0),
    ("Game mode", "Game mode: #1{player.gamemode}", 0),
    ("Durability", "Durability: #1{player.hand_or_offhand.durability}", -1),
    ("Position", "Pos: #1{floor(camera.pos.x)}, {floor(camera.pos.y)}, {floor(camera.pos.z)}", 0),
    ("Opposite Position", "{player.opposite_dimension != \"End\" ? player.opposite_dimension + \":\" : \"\"} #1{player.opposite_dimension != \"End\" ? \"\" + floor(camera.opposite_dim_pos.x) + \", \" + floor(camera.opposite_dim_pos.y) + \", \" + floor(camera.opposite_dim_pos.z) : \"\"}", 0),
    ("Looking at", "Looking at: #1{crosshair_target.value}", 0),
    ("Looking at with position", "Looking at: #1{crosshair_target.value} {crosshair_target.type != \"miss\" ? \"(\" + \"\" + floor(crosshair_target.value.pos.x) + \", \" + floor(crosshair_target.value.pos.y) + \", \" + floor(crosshair_target.value.pos.z) + \")\" : \"\"}", 0),
    ("Breaking progress", "Breaking progress: #1{round(player.breaking_progress * 100)}%", 0),
    ("Server", "Server: #1{server}", -1),
    ("Weather", "Weather: #1{server.weather}", 0),
    ("Biome", "Biome: #1{player.biome}", 0),
    ("World time", "Time: #1{server.time}", -1),
    ("Real time", "Time: #1{time}", -1),
    ("Rotation", "{camera.direction} #1({round(camera.yaw, 1)}, {round(camera.pitch, 1)})", 0),
    ("Module enabled", "Kill Aura: {meteor.is_module_active(\"kill-aura\") ? #2 \"ON\" : #3 \"OFF\"}", 0),
    ("Module enabled with info", "Kill Aura: {meteor.is_module_active(\"kill-aura\") ? #2 \"ON\" : #3 \"OFF\"} #1{meteor.get_module_info(\"kill-aura\")}", 0),
    ("Watermark", "{meteor.name} #1{meteor.version}", -1),
    ("Baritone", "Baritone: #1{baritone.process_name}", -1),
];
