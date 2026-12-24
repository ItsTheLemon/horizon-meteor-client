//! `systems.modules.misc.ServerSpoof`
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, boolean, string, strings};
use mod_api::text::{TextClick, TextHover, TextStyle};
use mod_api::{ClientHost, Text};
use std::cell::{Cell, RefCell};

#[derive(Clone)]
struct ServerSpoof {
    spoof_brand: Setting<bool>,
    brand: Setting<String>,
    resource_pack: Setting<bool>,
    block_channels: Setting<bool>,
    channels: Setting<Vec<String>>,
}

/// `ClientboundResourcePackPushPacket`
#[derive(Clone)]
pub struct Pack {
    pub id: u128,
    pub url: String,
    pub hash: String,
    pub required: bool,
}

thread_local! {
    static SETTINGS: RefCell<Option<ServerSpoof>> = const { RefCell::new(None) };
    static MSG: RefCell<Option<Pack>> = const { RefCell::new(None) };
    /// The packs a chat line offers, for its "[Accept Pack]".
    static OFFERED: RefCell<Vec<Pack>> = const { RefCell::new(Vec::new()) };
    /// `silentAcceptResourcePack`
    static SILENT: Cell<bool> = const { Cell::new(false) };
    static LOADED: Cell<bool> = const { Cell::new(false) };
}

pub fn register() {
    let mut info = Info::new(Category::Misc, "server-spoof", "Spoof client brand, resource pack and channels.");
    info.run_in_main_menu = true;
    crate::modules::add(info, |settings| {
        let sg = settings.default_group();
        let spoof_brand = sg.add(boolean("spoof-brand", "Whether or not to spoof the brand.", true));
        let on = spoof_brand.clone();
        let brand = sg.add(
            string("brand", "Specify the brand that will be send to the server. Horizon says \"vanilla\" while connecting; another brand is sent right after joining.", "vanilla").visible(move || on.get()),
        );
        let resource_pack = sg.add(boolean("resource-pack", "Spoof accepting server resource pack.", false));
        let block_channels = sg.add(boolean("block-channels", "Whether or not to block some channels.", true));
        let on = block_channels.clone();
        let channels = sg.add(
            strings(
                "channels",
                "If the channel contains the keyword, this outgoing channel will be blocked.",
                &["fabric", "minecraft:register"],
            )
            .visible(move || on.get()),
        );
        let module = ServerSpoof { spoof_brand, brand, resource_pack, block_channels, channels };
        SETTINGS.set(Some(module.clone()));
        module
    });
}

fn active() -> Option<ServerSpoof> {
    crate::modules::get("server-spoof").filter(|m| m.is_active())?;
    SETTINGS.with_borrow(Clone::clone)
}

/// What becomes of an outgoing custom payload.
pub enum Payload {
    Send,
    Cancel,
    /// `BrandPayload` with this brand goes instead.
    Brand(String),
}

/// `onPacketSend` of a `ServerboundCustomPayloadPacket`
pub fn payload(channel: &str) -> Payload {
    let Some(s) = active() else { return Payload::Send };
    if s.block_channels.get() {
        let id = channel.to_lowercase();
        if s.channels.with(|c| c.iter().any(|c| id.contains(&c.to_lowercase()))) {
            return Payload::Cancel;
        }
    }
    if s.spoof_brand.get() && channel == "minecraft:brand" {
        return Payload::Brand(s.brand.get());
    }
    Payload::Send
}

/// `onPacketSend` of a `ServerboundResourcePackPacket`: true keeps it back, so the server does not
/// see that the pack was not there when logging in.
pub fn hides_pack_status() -> bool {
    SILENT.get() && active().is_some()
}

/// `onPacketReceive`: true answers the pack as loaded, without it.
pub fn pack_pushed(pack: Pack) -> bool {
    if !active().is_some_and(|s| s.resource_pack.get()) {
        return false;
    }
    MSG.set(Some(pack));
    true
}

/// `DownloadedPackSourceMixin`: the packs are in, and their last answers go out in this same frame.
pub fn packs_loaded() {
    LOADED.set(true);
}

/// The frame after.
pub fn frame() {
    if LOADED.take() {
        SILENT.set(false);
    }
}

/// `getParsedResourcePackUrl`
fn is_web_url(url: &str) -> bool {
    let scheme = url.split_once(':').map(|(s, _)| s);
    scheme.is_some_and(|s| s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https"))
        && !url.chars().any(|c| c.is_whitespace() || c.is_control() || "\"<>\\^`{|}".contains(c))
}

/// The click on "[Accept Pack]".
fn accept(host: &mut dyn ClientHost, index: usize) {
    let Some(pack) = OFFERED.with_borrow(|o| o.get(index).cloned()) else { return };
    if !is_web_url(&pack.url) {
        if let Some(m) = crate::modules::get("server-spoof") {
            m.error(host, &format!("Invalid resource pack URL: {}", pack.url));
        }
        return;
    }
    SILENT.set(true);
    crate::client::push_pack(&pack);
}

fn link(text: &str, color: &str, click: TextClick, tip: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.to_owned());
    style.underlined = Some(true);
    style.click = Some(click);
    style.hover = Some(TextHover::Text(Box::new(Text::literal(tip))));
    Text::literal(text).with_style(style)
}

impl Behaviour for ServerSpoof {
    /// The game has already told the server "vanilla" by itself; another brand follows it.
    fn game_joined(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let brand = self.brand.get();
        if self.spoof_brand.get() && brand != "vanilla" {
            crate::client::send_brand(&brand);
        }
    }
    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        // logging in: kept until there is a world to say it in
        if host.local_player().is_none() {
            return;
        }
        let Some(pack) = MSG.take() else { return };
        let url = pack.url.clone();
        let kind = if pack.required { "a required " } else { "an optional " };
        let index = OFFERED.with_borrow_mut(|o| {
            o.push(pack);
            o.len() - 1
        });
        let accept = crate::chat::run_click(move |host| accept(host, index));
        let message = Text::literal("This server has ")
            .append(Text::literal(kind))
            .append(Text::literal("resource pack. "))
            .append(link("[Open URL]", "blue", TextClick::OpenUrl(url), "Click to open the pack url"))
            .append(Text::literal(" "))
            .append(link("[Accept Pack]", "dark_green", accept, "Click to accept and apply the pack."))
            .append(Text::literal("."));
        m.info_text(host, message);
    }
}
