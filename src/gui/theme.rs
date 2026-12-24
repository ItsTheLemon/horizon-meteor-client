//! `gui.themes.meteor.MeteorGuiTheme`, Meteor Rejects' `MeteorRoundedGuiTheme` and the persistence of `GuiTheme`/`GuiThemes`
//! (`meteor-client/gui/gui.nbt`, `gui/themes/Meteor.nbt`). Measures are window pixels.
use super::font::Writer;
use crate::nbt::{Compound, Tag};
use crate::settings::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

crate::meteor_enum!(pub enum AlignmentX { Left => "Left", Center => "Center", Right => "Right" });

pub type Col = SettingColor;

#[derive(Clone)]
pub struct ThreeState(pub Setting<Col>, pub Setting<Col>, pub Setting<Col>);

thread_local! {
    /// `disableHoverColor`: the mouse is over an open dropdown.
    static NO_HOVER: Cell<bool> = const { Cell::new(false) };
}
pub fn disable_hover(on: bool) {
    NO_HOVER.set(on);
}

impl ThreeState {
    pub fn get(&self, pressed: bool, hovered: bool) -> Col {
        self.get_always(pressed, hovered && !NO_HOVER.get())
    }
    /// `get(pressed, hovered, bypassDisableHoverColor)`
    pub fn get_always(&self, pressed: bool, hovered: bool) -> Col {
        if pressed {
            self.2.get()
        } else if hovered {
            self.1.get()
        } else {
            self.0.get()
        }
    }
}

#[derive(Clone, Copy)]
pub struct WindowConfig {
    pub x: f64,
    pub y: f64,
    pub expanded: bool,
}

pub struct Theme {
    pub name: &'static str,
    pub settings: Settings,
    pub scale: Setting<f64>,
    pub module_alignment: Setting<AlignmentX>,
    pub category_icons: Setting<bool>,
    pub modules_help_text: Setting<bool>,
    pub hide_hud: Setting<bool>,
    /// `round`, the rounded theme's only setting of its own.
    pub round: Option<Setting<i32>>,
    pub logged_in: Setting<Col>,
    pub accent: Setting<Col>,
    pub checkbox: Setting<Col>,
    pub plus: Setting<Col>,
    pub minus: Setting<Col>,
    pub favorite: Setting<Col>,
    pub text: Setting<Col>,
    pub text_secondary: Setting<Col>,
    pub text_highlight: Setting<Col>,
    pub title_text: Setting<Col>,
    pub placeholder: Setting<Col>,
    pub background: ThreeState,
    pub module_background: Setting<Col>,
    pub outline: ThreeState,
    pub separator_text: Setting<Col>,
    pub separator_center: Setting<Col>,
    pub separator_edges: Setting<Col>,
    pub scrollbar: ThreeState,
    pub slider_handle: ThreeState,
    pub slider_left: Setting<Col>,
    pub slider_right: Setting<Col>,
    /// text, braces, parenthesis, dots, commas, operators, strings, numbers, keywords, accessed objects
    pub starscript: [Setting<Col>; 10],
    pub windows: RefCell<Vec<(String, Rc<Cell<WindowConfig>>)>>,
}

const fn rgb(r: i32, g: i32, b: i32) -> Col {
    Col::new(r, g, b)
}
const fn rgba(r: i32, g: i32, b: i32, a: i32) -> Col {
    Col::rgba(r, g, b, a)
}

const ROUNDED: &str = "Meteor Rounded";

impl Theme {
    /// `roundAmount()`: 0 in the plain theme.
    pub fn round(&self) -> f64 {
        self.round.as_ref().map_or(0.0, |r| r.get() as f64)
    }
    fn new(name: &'static str) -> Self {
        let rounded = name == ROUNDED;
        let pick = |plain: f64, round: f64| if rounded { round } else { plain };
        let color_of = |plain: Col, round: Col| if rounded { round } else { plain };
        let settings = Settings::default();
        let general = settings.default_group();
        let colors = settings.group("Colors");
        let text_g = settings.group("Text");
        let bg = settings.group("Background");
        let outline_g = settings.group("Outline");
        let sep = settings.group("Separator");
        let scrollbar_g = settings.group("Scrollbar");
        let slider_g = settings.group("Slider");
        let starscript_g = settings.group("Starscript");
        let three = |g: &SettingGroup, names: [&'static str; 3], c: [Col; 3]| {
            ThreeState(g.add(color(names[0], "", c[0])), g.add(color(names[1], "", c[1])), g.add(color(names[2], "", c[2])))
        };

        let scale = general.add(
            double("scale", "Scale of the GUI.", 1.0)
                .min(pick(0.1, 0.75))
                .slider(pick(0.1, 0.75), 4)
                .on_slider_release()
                .on_changed(|_| crate::gui::relayout()),
        );
        let module_alignment =
            general.add(AlignmentX::setting("module-alignment", "Alignment of module titles.", AlignmentX::Center));
        let category_icons = general.add(boolean("category-icons", "Adds item icons to module categories.", false));
        let modules_help_text = general.add(boolean(
            "modules-help-text",
            if rounded { "Displays help text for modules." } else { "Toggle help text in the modules screen." },
            !rounded,
        ));
        let hide_hud = general.add(boolean("hide-HUD", "Hide HUD when in GUI.", false));
        let round = rounded.then(|| {
            general.add(int("round", "How much windows should be rounded", 0).min(0).max(20).slider(0, 15))
        });

        let accent = colors.add(color("accent-color", "Main color of the GUI.", color_of(rgb(145, 61, 226), rgb(135, 0, 255))));
        let checkbox = colors.add(color("checkbox-color", "Color of checkbox.", color_of(rgb(145, 61, 226), rgb(135, 0, 255))));
        let plus = colors.add(color("plus-color", "Color of plus button.", color_of(rgb(50, 255, 50), rgb(255, 255, 255))));
        let minus = colors.add(color("minus-color", "Color of minus button.", color_of(rgb(255, 50, 50), rgb(255, 255, 255))));
        let favorite = colors.add(color("favorite-color", "Color of checked favorite button.", color_of(rgb(250, 215, 0), rgb(255, 255, 0))));

        let text = text_g.add(color("text-color", "Color of text.", rgb(255, 255, 255)));
        let text_secondary =
            text_g.add(color("text-secondary-text-color", "Color of secondary text.", rgb(150, 150, 150)));
        let text_highlight =
            text_g.add(color("text-highlight-color", "Color of text highlighting.", rgba(45, 125, 245, 100)));
        let title_text = text_g.add(color("title-text-color", "Color of title text.", rgb(255, 255, 255)));
        let logged_in = text_g.add(color("logged-in-text-color", "Color of logged in account name.", rgb(45, 225, 45)));
        let placeholder = text_g.add(color("placeholder-color", "Color of placeholder text.", rgba(255, 255, 255, 20)));

        let background = three(
            &bg,
            ["background-color", "hovered-background-color", "pressed-background-color"],
            [rgba(20, 20, 20, 200), rgba(30, 30, 30, 200), rgba(40, 40, 40, 200)],
        );
        let module_background =
            bg.add(color("module-background-color", "Color of module background when active.", rgb(50, 50, 50)));
        let outline = three(
            &outline_g,
            ["outline-color", "hovered-outline-color", "pressed-outline-color"],
            [rgb(0, 0, 0), rgb(10, 10, 10), rgb(20, 20, 20)],
        );
        let separator_text = sep.add(color("separator-text-color", "Color of separator text", rgb(255, 255, 255)));
        let separator_center =
            sep.add(color("separator-center-color", "Center color of separators.", rgb(255, 255, 255)));
        let separator_edges =
            sep.add(color("separator-edges-color", "Color of separator edges.", rgba(225, 225, 225, 150)));
        let scrollbar = three(
            &scrollbar_g,
            ["Scrollbar-color", "hovered-Scrollbar-color", "pressed-Scrollbar-color"],
            [rgba(30, 30, 30, 200), rgba(40, 40, 40, 200), rgba(50, 50, 50, 200)],
        );
        let slider_handle = three(
            &slider_g,
            ["slider-handle-color", "hovered-slider-handle-color", "pressed-slider-handle-color"],
            [color_of(rgb(130, 0, 255), rgb(0, 255, 180)), color_of(rgb(140, 30, 255), rgb(0, 240, 165)), color_of(rgb(150, 60, 255), rgb(0, 225, 150))],
        );
        let slider_left = slider_g.add(color("slider-left-color", "Color of slider left part.", color_of(rgb(100, 35, 170), rgb(0, 150, 80))));
        let slider_right = slider_g.add(color("slider-right-color", "Color of slider right part.", rgb(50, 50, 50)));
        let starscript = [
            ("starscript-text-color", rgb(169, 183, 198)),
            ("starscript-braces-color", rgb(150, 150, 150)),
            ("starscript-parenthesis-color", rgb(169, 183, 198)),
            ("starscript-dots-color", rgb(169, 183, 198)),
            ("starscript-commas-color", rgb(169, 183, 198)),
            ("starscript-operators-color", rgb(169, 183, 198)),
            ("starscript-strings-color", rgb(106, 135, 89)),
            ("starscript-numbers-color", rgb(104, 141, 187)),
            ("starscript-keywords-color", rgb(204, 120, 50)),
            ("starscript-accessed-objects-color", rgb(152, 118, 170)),
        ]
        .map(|(name, c)| starscript_g.add(color(name, "Starscript code color.", c)));

        Theme {
            name,
            settings,
            scale,
            module_alignment,
            category_icons,
            modules_help_text,
            hide_hud,
            accent,
            checkbox,
            plus,
            minus,
            favorite,
            text,
            text_secondary,
            text_highlight,
            title_text,
            placeholder,
            background,
            module_background,
            outline,
            separator_text,
            separator_center,
            separator_edges,
            scrollbar,
            slider_handle,
            slider_left,
            slider_right,
            starscript,
            round,
            logged_in,
            windows: RefCell::default(),
        }
    }

    /// `scale(v)`.
    pub fn s(&self, v: f64) -> f64 {
        v * self.scale.get()
    }
    pub fn pad(&self) -> f64 {
        self.s(6.0)
    }

    pub fn text_width(&self, text: &str, title: bool) -> f64 {
        self.s(Writer::idle().width(text, false) * if title { 1.25 } else { 1.0 })
    }
    pub fn text_height(&self, title: bool) -> f64 {
        self.s(Writer::idle().height(false) * if title { 1.25 } else { 1.0 })
    }

    /// `getWindowConfig(id)`.
    pub fn window(&self, id: &str) -> Rc<Cell<WindowConfig>> {
        if let Some((_, c)) = self.windows.borrow().iter().find(|(n, _)| n == id) {
            return c.clone();
        }
        let c = Rc::new(Cell::new(WindowConfig { x: -1.0, y: -1.0, expanded: true }));
        self.windows.borrow_mut().push((id.to_owned(), c.clone()));
        c
    }

    /// `GuiTheme.toTag`.
    pub fn to_tag(&self) -> Compound {
        let mut windows = Compound::new();
        for (id, c) in self.windows.borrow().iter() {
            let c = c.get();
            let mut t = Compound::new();
            t.put_double("x", c.x).put_double("y", c.y).put_bool("expanded", c.expanded);
            windows.put(id, Tag::Compound(t));
        }
        let mut tag = Compound::new();
        tag.put_str("name", self.name);
        tag.put("settings", Tag::Compound(self.settings.to_tag()));
        tag.put("windowConfigs", Tag::Compound(windows));
        tag
    }

    pub fn from_tag(&self, tag: &Compound) {
        self.settings.from_tag(&tag.compound("settings"));
        for (id, v) in &tag.compound("windowConfigs").0 {
            if let Some(w) = v.as_compound() {
                self.window(id).set(WindowConfig {
                    x: w.double_or("x", -1.0),
                    y: w.double_or("y", -1.0),
                    expanded: w.bool_or("expanded", true),
                });
            }
        }
    }

    fn load(&self) {
        if let Some(tag) = crate::systems::read(&format!("gui/themes/{}", self.name)) {
            self.from_tag(&tag);
        }
    }

    pub fn save(&self) {
        crate::systems::write(&format!("gui/themes/{}", self.name), &self.to_tag());
        let mut gui = Compound::new();
        gui.put_str("currentTheme", self.name);
        crate::systems::write("gui/gui", &gui);
    }
}

thread_local! {
    static THEMES: Vec<Rc<Theme>> = names().iter().map(|n| Rc::new(Theme::new(n))).collect();
    static THEME: RefCell<Option<Rc<Theme>>> = const { RefCell::new(None) };
}

/// `GuiThemes.getNames`.
pub fn names() -> [&'static str; 2] {
    ["Meteor", ROUNDED]
}

/// `GuiThemes.select`: saves the theme in use, then loads the named one from its file.
pub fn select(name: &str) {
    let Some(theme) = THEMES.with(|t| t.iter().find(|t| t.name == name).cloned()) else { return };
    let old = THEME.replace(Some(theme.clone()));
    if let Some(old) = &old {
        old.save();
    }
    theme.load();
    if old.is_some() {
        theme.save();
    }
}

/// `GuiThemes.get`; the first call picks the theme of `gui.nbt`.
pub fn get() -> Rc<Theme> {
    if let Some(t) = THEME.with_borrow(Clone::clone) {
        return t;
    }
    if let Some(t) = crate::systems::read("gui/gui") {
        select(t.str_or("currentTheme", ""));
    }
    if THEME.with_borrow(Option::is_none) {
        select("Meteor");
    }
    THEME.with_borrow(Clone::clone).expect("the plain theme is always there")
}

/// `Fonts.FONT_FAMILIES`' names.
pub fn families() -> Vec<String> {
    vec![".SF Camera".to_owned(), "Comfortaa".to_owned()]
}
