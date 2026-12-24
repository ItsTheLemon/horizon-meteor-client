//! `systems.config.Config` (`meteor-client/config.nbt`).
use crate::nbt::{Compound, Tag};
use crate::settings::*;
use std::cell::RefCell;
use std::rc::Rc;

crate::meteor_enum!(pub enum ButtonPosition {
    TopLeft => "TopLeft",
    TopRight => "TopRight",
    BottomLeft => "BottomLeft",
    BottomRight => "BottomRight",
    Hidden => "Hidden",
});

/// `MeteorClient.VERSION` without the build number.
const VERSION: &str = "26.3";

pub struct Config {
    pub settings: Settings,
    pub custom_font: Setting<bool>,
    pub font: Setting<FontFace>,
    pub rainbow_speed: Setting<f64>,
    pub title_screen_credits: Setting<bool>,
    pub title_screen_splashes: Setting<bool>,
    pub custom_window_title: Setting<bool>,
    pub custom_window_title_text: Setting<String>,
    pub friend_color: Setting<SettingColor>,
    pub sync_list_setting_widths: Setting<bool>,
    pub account_button_anchor: Setting<ButtonPosition>,
    pub show_account_status: Setting<bool>,
    pub proxies_button_anchor: Setting<ButtonPosition>,
    pub show_proxies_status: Setting<bool>,
    pub hidden_modules: Setting<Vec<String>>,
    pub module_search_count: Setting<i32>,
    pub module_aliases: Setting<bool>,
    pub prefix: Setting<String>,
    pub chat_feedback: Setting<bool>,
    pub delete_chat_feedback: Setting<bool>,
    pub rotation_hold_ticks: Setting<i32>,
    pub use_team_color: Setting<bool>,
    pub dont_show_again_prompts: RefCell<Vec<String>>,
}

impl Config {
    fn new() -> Self {
        let settings = Settings::default();
        let visual = settings.group("Visual");
        let modules = settings.group("Modules");
        let chat = settings.group("Chat");
        let misc = settings.group("Misc");

        let custom_font = visual.add(boolean("custom-font", "Use a custom font.", true));
        let on = custom_font.clone();
        let font = visual.add(font_face("font", "Custom font to use.", "Comfortaa").visible(move || on.get()).on_changed(|_| {
            // `Fonts.load`
            crate::gui::later(|_| super::hud::get().custom_font_changed());
        }));
        let rainbow_speed = visual
            .add(double("rainbow-speed", "The global rainbow speed.", 0.5).range(0, 10).slider_max(5));
        let title_screen_credits =
            visual.add(boolean("title-screen-credits", "Show Meteor credits on title screen", true));
        let title_screen_splashes =
            visual.add(boolean("title-screen-splashes", "Show Meteor splash texts on title screen", true));
        let custom_window_title =
            visual.add(boolean("custom-window-title", "Show custom text in the window title.", false)
                .on_module_activated(|_| crate::gui::later_quietly(|host| crate::title_screen::update_title(host)))
                .on_changed(|_| crate::gui::later_quietly(|host| crate::title_screen::update_title(host))));
        let on = custom_window_title.clone();
        let custom_window_title_text = visual.add(
            string("window-title-text", "The text it displays in the window title.", "Minecraft {mc_version} - {meteor.name} {meteor.version}")
                .visible(move || on.get())
                .on_changed(|_| crate::gui::later_quietly(|host| crate::title_screen::update_title(host))),
        );
        let friend_color = visual
            .add(color("friend-color", "The color used to show friends.", SettingColor::new(0, 255, 180)));
        let sync_list_setting_widths = visual.add(boolean(
            "sync-list-setting-widths",
            "Prevents the list setting screens from moving around as you add & remove elements.",
            false,
        ));
        let account_button_anchor = visual.add(ButtonPosition::setting(
            "accounts-button",
            "Controls the position and visibility of the accounts button in the multiplayer screen.",
            ButtonPosition::TopRight,
        ));
        let show_account_status = visual.add(boolean(
            "account-status",
            "Shows information about the current account in the multiplayer screen.",
            true,
        ));
        let proxies_button_anchor = visual.add(ButtonPosition::setting(
            "proxies-button",
            "Controls the position and visibility of the proxies button in the multiplayer screen.",
            ButtonPosition::TopRight,
        ));
        let show_proxies_status = visual.add(boolean(
            "proxy-status",
            "Shows information about the current proxy in the multiplayer screen.",
            true,
        ));

        let hidden_modules = modules.add(list(
            ListOf::Module,
            "hidden-modules",
            "Prevent these modules from being rendered as options in the clickgui.",
            &[],
        ));
        let module_search_count = modules.add(
            int("module-search-count", "Amount of modules and settings to be shown in the module search bar.", 8)
                .min(1)
                .slider_max(12),
        );
        let module_aliases = modules.add(boolean(
            "search-module-aliases",
            "Whether or not module aliases will be used in the module search bar.",
            true,
        ));

        let prefix = chat.add(string("prefix", "Prefix.", "."));
        let chat_feedback =
            chat.add(boolean("chat-feedback", "Sends chat feedback when meteor performs certain actions.", true));
        let on = chat_feedback.clone();
        let delete_chat_feedback = chat.add(
            boolean("delete-chat-feedback", "Delete previous matching chat feedback to keep chat clear.", true)
                .visible(move || on.get()),
        );

        let rotation_hold_ticks = misc.add(int(
            "rotation-hold",
            "Hold long to hold server side rotation when not sending any packets.",
            4,
        ));
        let use_team_color =
            misc.add(boolean("use-team-color", "Uses player's team color for rendering things like esp and tracers.", true));

        Config {
            settings,
            custom_font,
            font,
            rainbow_speed,
            title_screen_credits,
            title_screen_splashes,
            custom_window_title,
            custom_window_title_text,
            friend_color,
            sync_list_setting_widths,
            account_button_anchor,
            show_account_status,
            proxies_button_anchor,
            show_proxies_status,
            hidden_modules,
            module_search_count,
            module_aliases,
            prefix,
            chat_feedback,
            delete_chat_feedback,
            rotation_hold_ticks,
            use_team_color,
            dont_show_again_prompts: RefCell::default(),
        }
    }
}

thread_local! {
    static CONFIG: Rc<Config> = Rc::new(Config::new());
}

pub fn get() -> Rc<Config> {
    CONFIG.with(Clone::clone)
}

pub fn from_tag(tag: &Compound) {
    let c = get();
    if tag.contains("settings") {
        c.settings.from_tag(&tag.compound("settings"));
    }
    if tag.contains("dontShowAgainPrompts") {
        c.dont_show_again_prompts.replace(tag.strings("dontShowAgainPrompts"));
    }
}

pub fn to_tag() -> Compound {
    let c = get();
    let mut tag = Compound::new();
    tag.put_str("version", VERSION);
    tag.put("settings", Tag::Compound(c.settings.to_tag()));
    let prompts = c.dont_show_again_prompts.borrow().iter().map(|s| Tag::str(s.clone())).collect();
    tag.put("dontShowAgainPrompts", Tag::list(prompts));
    tag
}

pub fn load() {
    if let Some(tag) = super::read("config") {
        from_tag(&tag);
    }
}

pub fn save() {
    super::write("config", &to_tag());
}
