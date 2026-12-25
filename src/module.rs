//! `systems.modules.Module` / `Category` and the event trait a module implements.
use crate::motion::{In, Me, Out, PlayerMove};
use crate::nbt::Compound;
use crate::settings::{Keybind, Settings, name_to_title};
use mod_api::{ClientHost, DrawContext, Flow};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Combat,
    Player,
    Movement,
    Render,
    World,
    Misc,
    /// `new Category(name, icon)` of another mod: see [`register_category`].
    Custom(&'static CustomCategory),
}

/// A category of another mod: its name, and the item that is its icon in the click GUI.
#[derive(Debug, PartialEq, Eq)]
pub struct CustomCategory {
    pub name: &'static str,
    pub icon: &'static str,
}

thread_local! {
    static CUSTOM: RefCell<Vec<&'static CustomCategory>> = const { RefCell::new(Vec::new()) };
}

/// `Modules.registerCategory`: its window comes after Meteor's own, in the order of the calls.
pub fn register_category(category: &'static CustomCategory) {
    CUSTOM.with_borrow_mut(|all| {
        if !all.contains(&category) {
            all.push(category);
        }
    });
}

impl Category {
    const OWN: [Category; 6] = [Self::Combat, Self::Player, Self::Movement, Self::Render, Self::World, Self::Misc];
    /// `Modules.loopCategories()`.
    pub fn all() -> Vec<Category> {
        CUSTOM.with_borrow(|custom| Self::OWN.into_iter().chain(custom.iter().map(|c| Self::Custom(*c))).collect())
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Combat => "Combat",
            Self::Player => "Player",
            Self::Movement => "Movement",
            Self::Render => "Render",
            Self::World => "World",
            Self::Misc => "Misc",
            Self::Custom(c) => c.name,
        }
    }
    /// The category's icon item in the click GUI.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Combat => "minecraft:golden_sword",
            Self::Player => "minecraft:armor_stand",
            Self::Movement => "minecraft:diamond_boots",
            Self::Render => "minecraft:glass",
            Self::World => "minecraft:grass_block",
            Self::Misc => "minecraft:lava_bucket",
            Self::Custom(c) => c.icon,
        }
    }
}

/// Java's `@EventHandler` methods. Add a method here (with a default) when a module needs an event
/// that is not listed yet, and dispatch it from `events` in lib.rs with [`crate::modules::each_active`].
/// Every method gets the module itself (`m`: settings, `m.info(..)`, `m.queue_toggle()`).
#[allow(unused_variables)]
pub trait Behaviour {
    fn on_activate(&mut self, m: &Module, host: &mut dyn ClientHost) {}
    fn on_deactivate(&mut self, m: &Module, host: &mut dyn ClientHost) {}
    /// A module outside the Movement category that needs its events (`player_move`, `clip_at_ledge`...) says true.
    fn moves_player(&self) -> bool {
        false
    }
    /// `GameJoinedEvent`, for the modules that stay on in the main menu: the others only start with it.
    fn game_joined(&mut self, m: &Module, host: &mut dyn ClientHost) {}
    /// `GameLeftEvent`, before the module is deactivated.
    fn game_left(&mut self, m: &Module, host: &mut dyn ClientHost) {}
    /// The priorities of this module's `TickEvent.Pre` handlers (`EventPriority`: HIGHEST 200, HIGH 100,
    /// MEDIUM 0, LOW -100, LOWEST -200), and the handler for each.
    fn tick_priorities(&self) -> &'static [i32] {
        &[0]
    }
    fn tick_pre_at(&mut self, m: &Module, host: &mut dyn ClientHost, priority: i32) {
        self.tick_pre(m, host);
    }
    /// `TickEvent.Pre` / `Post`.
    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {}
    fn tick_post(&mut self, m: &Module, host: &mut dyn ClientHost) {}
    /// `ItemUseCrosshairTargetEvent` (from inside the game): true uses the item on nothing.
    fn item_use_no_target(&self, m: &Module) -> bool {
        false
    }
    /// `SendMovementPacketsEvent.Pre` / `Post`: around the player's own movement packet.
    fn movement_packets_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {}
    fn movement_packets_post(&mut self, m: &Module, host: &mut dyn ClientHost) {}
    /// A rotation this module queued with [`crate::rotations::call`] has reached the server.
    fn rotated(&mut self, m: &Module, host: &mut dyn ClientHost, tag: i32) {}
    /// `DoAttackEvent`: the attack key's click is about to run.
    fn do_attack(&mut self, m: &Module, host: &mut dyn ClientHost) {}
    /// `AttackEntityEvent`: `gameMode.attack` is about to run; true stops it.
    fn attack_entity(&mut self, m: &Module, host: &mut dyn ClientHost, id: u32) -> bool {
        false
    }
    /// The same at `EventPriority.HIGH`, before every `attack_entity`.
    fn attack_entity_high(&mut self, m: &Module, host: &mut dyn ClientHost, id: u32) -> bool {
        false
    }
    /// `PacketEvent.Send` of that attack's packet; true keeps only the packet back.
    fn attack_packet(&mut self, m: &Module, host: &mut dyn ClientHost, id: u32) -> bool {
        false
    }
    /// `PacketEvent.Receive` of a `ClientboundEntityEventPacket` (35: a totem popped).
    fn entity_event(&mut self, m: &Module, host: &mut dyn ClientHost, id: u32, event: i8) {}
    /// The `ClientboundPlayerCombatKillPacket` that names this player.
    fn player_killed(&mut self, m: &Module, host: &mut dyn ClientHost) {}
    /// `EntityAddedEvent` / `EntityRemovedEvent`.
    fn entity_added(&mut self, m: &Module, host: &mut dyn ClientHost, id: u32) {}
    fn entity_removed(&mut self, m: &Module, host: &mut dyn ClientHost, id: u32) {}
    /// `PacketEvent.Receive` at `HIGHEST + 1`, as the packet comes in; `name` is its `PacketType`,
    /// `data` its contents as text. True cancels it.
    fn packet_arrives(&mut self, m: &Module, name: &str, data: &dyn Fn() -> String) -> bool {
        false
    }
    /// `PacketEvent.Send` at `HIGHEST + 1`; true cancels it.
    fn packet_leaves(&mut self, m: &Module, name: &str, data: &dyn Fn() -> String) -> bool {
        false
    }
    /// `ClientboundPlayerInfoUpdatePacket`; the names of `newEntries()` when it adds players.
    fn players_updated(&mut self, m: &Module, host: &mut dyn ClientHost, added: Option<&[String]>) {}
    /// `ClientboundPlayerInfoRemovePacket`, before the game takes it.
    fn players_removed(&mut self, m: &Module, host: &mut dyn ClientHost, ids: &[u128]) {}
    /// `OpenScreenEvent`, seen on the tick after the screen appears; `id` is Horizon's screen id.
    fn screen_opened(&mut self, m: &Module, host: &mut dyn ClientHost, id: &str) {}
    /// `OpenScreenEvent` as the screen opens; `menu` is its menu type. True cancels it.
    fn screen_opening(&mut self, m: &Module, host: &dyn ClientHost, menu: Option<&str>) -> bool {
        false
    }
    /// `Render2DEvent`.
    fn render_2d(&mut self, m: &Module, host: &dyn ClientHost, draw: &mut dyn DrawContext) {}
    /// `Render3DEvent`.
    fn render_3d(&mut self, m: &Module, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {}
    /// `Render3DEvent` for what a module does beside drawing: after a frame in a world. Here, unlike in [`Self::render_3d`], the game may be changed.
    fn frame(&mut self, m: &Module, host: &mut dyn ClientHost, frame: Frame) {}
    /// `PacketEvent.Receive` / `Send`.
    fn packet_receive(&mut self, m: &Module, host: &mut dyn ClientHost, event: &mut mod_api::ClientPacketEvent<'_>) {}
    fn packet_send(&mut self, m: &Module, host: &dyn ClientHost, event: &mut mod_api::ClientPacketSendEvent<'_>) -> Flow {
        Flow::Continue
    }
    /// `SendMessageEvent`: change `message` or set `cancel`.
    fn send_message(&mut self, m: &Module, host: &mut dyn ClientHost, message: &mut String, cancel: &mut bool) {}
    /// `KeyInputEvent`.
    fn key(&mut self, m: &Module, host: &mut dyn ClientHost, event: &mod_api::InputKeyEvent<'_>) {}
    fn camera_distance(&mut self, m: &Module, distance: &mut f32) {}
    /// `GuiGraphics` item icons, before each is drawn.
    fn item_icon(&mut self, m: &Module, host: &dyn ClientHost, item: mod_api::ItemKey, at: [f32; 2], draw: &mut dyn DrawContext) {}
    /// `BlockUpdateEvent`: the block at `pos` of the client's level changed.
    fn block_changed(&mut self, m: &Module, host: &dyn ClientHost, pos: [i32; 3]) {}
    /// `ChunkDataEvent`: a server sent this chunk.
    fn chunk_load(&mut self, m: &Module, host: &dyn ClientHost, chunk: [i32; 2]) {}
    /// `ItemStackTooltipEvent`.
    fn item_tooltip(&mut self, m: &Module, host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {}
    /// The same for a stack that hides its tooltip.
    fn hidden_tooltip(&mut self, host: &dyn ClientHost, stack: &mod_api::ItemStack, lines: &mut Vec<(mod_api::Text, u32)>) {}
    /// `TooltipDataEvent`: the size of the picture under this stack's tooltip.
    fn tooltip_component(&mut self, m: &Module, host: &dyn ClientHost, stack: &mod_api::ItemStack) -> Option<[f32; 2]> {
        None
    }
    fn tooltip_component_draw(&mut self, m: &Module, host: &dyn ClientHost, stack: &mod_api::ItemStack, origin: [f32; 2], size: [f32; 2], draw: &mut dyn DrawContext) {}
    /// A key or mouse button pressed on a screen that is not Meteor's; true takes it.
    fn screen_press(&mut self, m: &Module, host: &dyn ClientHost, key: &str) -> bool {
        false
    }
    /// InventoryTweaks: sort the part of the open menu this slot is in.
    fn sort(&mut self, host: &dyn ClientHost, slot: usize) {}
    /// `StartBreakingBlockEvent`, from inside the game (no host: queue it for the next tick).
    /// `breakable` is `BlockUtils.canBreak`. True cancels the dig.
    fn start_breaking(&mut self, m: &Module, pos: [i32; 3], face: [i32; 3], breakable: bool) -> bool {
        false
    }
    /// The sign editor closed and its text went to the server (from inside the game).
    fn sign_sent(&mut self, m: &Module, lines: [String; 4], front: bool) {}
    /// A sign editor is about to open (from inside the game). True keeps it shut.
    fn sign_opening(&mut self, m: &Module, pos: [i32; 3]) -> bool {
        false
    }
    /// What a module saves beside its settings (`toTag` and `fromTag` overrides).
    fn save_extra(&self, t: &mut Compound) {}
    fn load_extra(&mut self, t: &Compound) {}
    /// `Module.getWidget`.
    fn widget(&self) -> Option<crate::gui::widget::VList> {
        None
    }
    /// `StartBreakingBlockEvent` at `EventPriority.HIGH`, before every `start_breaking`; true cancels it.
    fn start_breaking_high(&mut self, m: &Module, pos: [i32; 3], breakable: bool) -> bool {
        false
    }
    /// `InteractBlockEvent` and `InteractEntityEvent`, from inside the game before anything is sent;
    /// true cancels it (`InteractionResult.FAIL`).
    fn interact_block(&mut self, m: &Module, pos: [i32; 3], offhand: bool) -> bool {
        false
    }
    fn interact_entity(&mut self, m: &Module, host: &dyn ClientHost, e: mod_api::EntityRef, offhand: bool) -> bool {
        false
    }
    /// `InteractItemEvent`: `gameMode.useItem` is about to run; true ends it as a success.
    fn interact_item(&mut self, m: &Module, host: &dyn ClientHost, offhand: bool) -> bool {
        false
    }
    /// `DropItemsEvent` (from inside the game): true keeps the stack.
    fn drop_item(&mut self, m: &Module, host: &dyn ClientHost, stack: &mod_api::ItemStack) -> bool {
        false
    }
    /// `DoItemUseEvent`, with the eyes and the look of the frame: true stops the whole use.
    fn item_use(&mut self, m: &Module, host: &dyn ClientHost, eye: [f64; 3], look: [f64; 3]) -> bool {
        false
    }
    /// `StoppedUsingItemEvent` / `FinishUsingItemEvent` of the player's item.
    fn using_ended(&mut self, m: &Module, host: &mut dyn ClientHost) {}
    /// A `sendToggledMsg` override: the message instead of "Toggled ... on".
    fn toggled_message(&self, m: &Module) -> Option<String> {
        None
    }
    /// `InteractBlockEvent` (from inside the game).
    fn block_used(&mut self, m: &Module, pos: [i32; 3]) {}
    fn hides_block_outline(&self) -> bool {
        false
    }
    /// `MouseClickEvent`; `key` is the vanilla name (`key.mouse.middle`).
    fn mouse_button(&mut self, m: &Module, host: &mut dyn ClientHost, key: &str, pressed: bool) {}
    /// `MouseClickEvent` of a module that may cancel it: true, and the game does not get the click.
    fn mouse_click(&mut self, m: &Module, host: &mut dyn ClientHost, key: &str, pressed: bool) -> bool {
        false
    }
    /// The time of day and weather this client draws (`sky_environment`): Java changes the client
    /// level's clock and weather.
    fn sky_environment(&mut self, m: &Module, host: &dyn ClientHost, day_time: &mut i64, rain: &mut f32, thunder: &mut f32) {}
    /// The glowing outline of an entity being drawn (Java's `outlineColor` mixins).
    fn entity_outline(&mut self, m: &Module, host: &dyn ClientHost, id: u32, kind: &str, outline: &mut Option<u32>) {}
    /// The width of the tab list's latency column (13 pixels in vanilla).
    fn tab_list_latency_width(&mut self, m: &Module, host: &dyn ClientHost, width: &mut i32) {}
    /// A row's ping icon; true draws none.
    fn tab_list_latency_draw(&mut self, m: &Module, latency: i32, bounds: [i32; 4]) -> bool {
        false
    }
    /// The local player's movement keys, read and about to be applied.
    fn movement_input(&mut self, m: &Module, host: &dyn ClientHost, event: &mut mod_api::MovementInputEvent) {}
    /// `PlayerMoveEvent`: the player is about to move by `e.movement`.
    fn player_move(&mut self, m: &Module, me: Me, e: &mut PlayerMove) {}
    /// `PacketEvent.Send` of the packets in [`Out`], which may be changed; false cancels.
    fn packet_sending(&mut self, m: &Module, me: Me, packet: &mut Out) -> bool {
        true
    }
    /// `PacketEvent.Sent` of the same packets.
    fn packet_sent(&mut self, m: &Module, me: Me, packet: &Out) {}
    /// `PacketEvent.Receive` of the packets in [`In`], which may be changed; false cancels.
    fn packet_received(&mut self, m: &Module, me: Me, packet: &mut In) -> bool {
        true
    }
    /// `SendMovementPacketsEvent.Pre` / `Post`.
    fn send_movement_pre(&mut self, m: &Module, me: Me) {}
    fn send_movement_post(&mut self, m: &Module, me: Me) {}
    /// `ClipAtLedgeEvent.setClip`.
    fn clip_at_ledge(&mut self, m: &Module, me: Me, clip: &mut Option<bool>) {}
    /// `CanWalkOnFluidEvent` for the fluid at the player's feet.
    fn walk_on_fluid(&mut self, m: &Module, me: Me, fluid: &str, walk: &mut bool) {}
    /// `CollisionShapeEvent`: boxes to stand on beside the blocks', in `min`..`max`.
    fn solid_shapes(&mut self, m: &Module, me: Me, min: [f64; 3], max: [f64; 3], out: &mut Vec<[f64; 6]>) {}
    /// `InteractItemEvent`: an answer (whether the click ends there) stops the item's use and its packet.
    fn use_item_event(&mut self, m: &Module, me: Me, offhand: bool, answer: &mut Option<bool>) {}
    /// `JumpVelocityMultiplierEvent`.
    fn jump_velocity(&mut self, m: &Module, multiplier: &mut f32) {}
    /// The player's view is about to turn (`Entity.turn` units); true turns it not.
    fn player_turn(&mut self, m: &Module, xo: f64, yo: f64) -> bool {
        false
    }
    /// The camera a frame is drawn from (`Camera.update`).
    fn camera_pose(&mut self, m: &Module, partial: f32, position: &mut [f64; 3], yaw: &mut f32, pitch: &mut f32) {}
    /// True draws the player's own model (`Camera.isDetached`).
    fn camera_detached(&mut self, m: &Module) -> bool {
        false
    }
    /// True leaves a first-person hand out.
    fn render_hand(&mut self, m: &Module) -> bool {
        false
    }
    /// The scroll wheel in game; true keeps it from the hotbar.
    fn mouse_scrolling(&mut self, m: &Module, host: &dyn ClientHost, scroll: f64) -> bool {
        false
    }
    /// The field of view multiplier from the player's state.
    fn fov_modifier(&mut self, m: &Module, modifier: &mut f32) {}
    /// `getInfoString()`: shown beside the name in the active-modules HUD.
    fn info_string(&self) -> Option<String> {
        None
    }
}

/// `Render3DEvent.frameTime` in seconds, and `tickDelta`.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub delta: f64,
    pub partial: f32,
}

/// What the Java constructor passes to `super(..)`, plus the public flags a module may change.
pub struct Info {
    pub category: Category,
    pub name: &'static str,
    pub description: &'static str,
    pub aliases: &'static [&'static str],
    pub run_in_main_menu: bool,
    pub serialize: bool,
}

impl Info {
    pub fn new(category: Category, name: &'static str, description: &'static str) -> Self {
        Info { category, name, description, aliases: &[], run_in_main_menu: false, serialize: true }
    }
    pub fn aliases(mut self, aliases: &'static [&'static str]) -> Self {
        self.aliases = aliases;
        self
    }
}

pub struct Module {
    pub info: Info,
    pub title: String,
    /// Random per launch: `Color.fromHsv(random, 0.35, 1)`.
    pub color: [i32; 3],
    pub settings: Settings,
    pub keybind: RefCell<Keybind>,
    pub toggle_on_bind_release: Cell<bool>,
    pub chat_feedback: Cell<bool>,
    pub favorite: Cell<bool>,
    pub(crate) active: Cell<bool>,
    /// Java's event-bus subscription: active and in a world (or `runInMainMenu`).
    pub(crate) subscribed: Cell<bool>,
    pub(crate) toggle_queued: Cell<bool>,
    pub behaviour: RefCell<Box<dyn Behaviour>>,
}

impl Module {
    pub(crate) fn new(info: Info, hue: f32, settings: Settings, behaviour: Box<dyn Behaviour>) -> Rc<Module> {
        Rc::new(Module {
            title: name_to_title(info.name),
            color: crate::settings::color::hsb_to_rgb(hue, 0.35, 1.0),
            info,
            settings,
            keybind: RefCell::default(),
            toggle_on_bind_release: Cell::new(false),
            chat_feedback: Cell::new(true),
            favorite: Cell::new(false),
            active: Cell::new(false),
            subscribed: Cell::new(false),
            toggle_queued: Cell::new(false),
            behaviour: RefCell::new(behaviour),
        })
    }
    pub fn is_active(&self) -> bool {
        self.active.get()
    }
    /// `toggle()` from inside one of the module's own events (or a read-only hook): done at the next
    /// writable hook.
    pub fn queue_toggle(&self) {
        self.toggle_queued.set(true);
        // as in Java it hears no more events from here on
        self.subscribed.set(false);
    }
    pub fn info(&self, host: &mut dyn ClientHost, message: &str) {
        crate::chat::info_prefix(host, &self.title, message);
    }
    pub fn info_text(&self, host: &mut dyn ClientHost, message: mod_api::Text) {
        crate::chat::send_text(host, "", Some((&self.title, "light_purple")), message);
    }
    pub fn warning(&self, host: &mut dyn ClientHost, message: &str) {
        crate::chat::warning_prefix(host, &self.title, message);
    }
    pub fn error(&self, host: &mut dyn ClientHost, message: &str) {
        crate::chat::error_prefix(host, &self.title, message);
    }
    /// `sendToggledMsg()`.
    pub fn send_toggled_msg(&self, host: &mut dyn ClientHost) {
        if crate::systems::config::get().chat_feedback.get() && self.chat_feedback.get() {
            let state = if self.is_active() { "§aon" } else { "§coff" };
            let own = self.behaviour.try_borrow().ok().and_then(|b| b.toggled_message(self));
            let msg = own.unwrap_or_else(|| format!("Toggled (highlight){}(default) {state}(default).", self.title));
            crate::chat::send_msg(host, self.info.name, None, "gray", &msg);
        }
    }
    pub fn to_tag(&self) -> Option<Compound> {
        if !self.info.serialize {
            return None;
        }
        let mut t = Compound::new();
        t.put_str("name", self.info.name);
        t.put("keybind", crate::nbt::Tag::Compound(self.keybind.borrow().to_tag()));
        t.put_bool("toggleOnKeyRelease", self.toggle_on_bind_release.get());
        t.put_bool("chatFeedback", self.chat_feedback.get());
        t.put_bool("favorite", self.favorite.get());
        t.put("settings", crate::nbt::Tag::Compound(self.settings.to_tag()));
        t.put_bool("active", self.is_active());
        if let Ok(b) = self.behaviour.try_borrow() {
            b.save_extra(&mut t);
        }
        Some(t)
    }
    /// Everything but `active`, which the registry applies (it needs the host).
    pub fn from_tag(&self, t: &Compound) {
        self.keybind.borrow_mut().from_tag(&t.compound("keybind"));
        self.toggle_on_bind_release.set(t.bool_or("toggleOnKeyRelease", false));
        self.chat_feedback.set(t.bool_or("chatFeedback", true));
        self.favorite.set(t.bool_or("favorite", false));
        if let Some(s) = t.get("settings").and_then(crate::nbt::Tag::as_compound) {
            self.settings.from_tag(s);
        }
        if let Ok(mut b) = self.behaviour.try_borrow_mut() {
            b.load_extra(t);
        }
    }
}
