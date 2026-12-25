//! Meteor Client (GPL-3.0, Meteor Development) translated for Horizon. This file is the event bus:
//! each Horizon hook here posts Meteor's event to the active modules.
pub mod chat;
pub mod client;
pub mod commands;
pub mod damage;
pub mod fakeplayer;
pub mod fakes;
pub mod file_dialog;
pub mod files;
pub mod filters;
pub mod game;
pub mod gui;
pub mod http;
pub mod hud;
pub mod interact;
pub mod inv;
pub mod json;
pub mod keys;
pub mod listeners;
pub mod legacy_packets;
pub mod mobs;
pub mod module;
pub mod modules;
pub mod motion;
pub mod nbt;
pub mod pathing;
pub mod place;
pub mod player;
pub mod player_ops;
pub mod renderer;
pub mod rotations;
pub mod settings;
pub mod snapper;
pub mod starscript;
pub mod systems;
pub mod tick_rate;
pub mod title_screen;
pub mod utils;

/// Called by the mixin helpers of `src/mixin/render`.
pub use fancy_regex;
pub use modules::render::tab;
pub mod freecam {
    pub use crate::modules::render::freecam_aim as aim;
    pub use crate::modules::render::freecam_hand as hand;
}

use mod_api::{ClientHost, ClientTickPostEvent, ClientTickPreEvent, DrawContext, Flow, Hooks, KeyAction};
use std::cell::{Cell, RefCell};

pub const ID: &str = "meteor_client";

/// The hue rainbow colours show now.
pub(crate) fn rainbow_rgb() -> [i32; 3] {
    RAINBOW.get().rgb
}

thread_local! {
    static RAINBOW: Cell<settings::color::Rainbow> = Cell::default();
    static SCREEN: RefCell<Option<String>> = RefCell::default();
}

static PERMISSION: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// The client's permission level, which the mod API does not give: `mixin/render/permission.rs`.
pub fn note_permission(level: i32) {
    PERMISSION.store(level, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn permission() -> i32 {
    PERMISSION.load(std::sync::atomic::Ordering::Relaxed)
}

/// `hasPermission(COMMANDS_GAMEMASTER)`.
pub(crate) fn operator() -> bool {
    PERMISSION.load(std::sync::atomic::Ordering::Relaxed) >= 2
}

thread_local! {
    /// `Render2DEvent` was drawn in this frame, below the open screen.
    static DRAWN_2D: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The HUD layer below vanilla's others, for `render$preGui`.
const LAYER_2D: &str = "meteor_client:render_2d";

/// `meteor$render2D`
fn render_2d(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    modules::each_active(|m, b| b.render_2d(m, host, &mut *draw));
    // under Meteor's own screens it is drawn with them: nothing else is
    if !gui::is_open(host) {
        let ticks = draw.game_time_delta_ticks() as f64;
        systems::hud::get().render(host, draw, utils::hud_hidden(), ticks);
    }
}

/// `render$preGui`: with a screen that is not Meteor's, it goes below the whole GUI.
fn render_2d_below(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    if host.current_screen().is_some() && !gui::is_open(host) && !DRAWN_2D.replace(true) {
        render_2d(host, draw);
    }
}

pub(crate) fn screen_id(host: &dyn ClientHost) -> Option<String> {
    host.current_screen().map(|s| s.id.to_string())
}

/// `GLFW` button number -> vanilla key name.
pub(crate) fn mouse_key(button: i32) -> String {
    match button {
        0 => "key.mouse.left".to_owned(),
        1 => "key.mouse.right".to_owned(),
        2 => "key.mouse.middle".to_owned(),
        n => format!("key.mouse.{}", n + 1),
    }
}

/// `onKey` / `onMouseClick` of `Modules` and `KeybindSetting`.
fn input(host: &mut dyn ClientHost, key: &str, modifiers: u32, press: bool) {
    // `KeybindSetting`'s own handler runs whatever screen is open.
    if !press {
        modules::setting_key_actions(key, modifiers);
        systems::hud::get().setting_key_actions(key, modifiers);
        // a listening keybind button takes the release, however it is told of it
        if gui::is_binding() {
            gui::key_released(host, key, modifiers);
        }
        if commands::systems::on_binding(host, key, modifiers) {
            return;
        }
    }
    if press && host.current_screen().is_none() {
        gui::click_open_commands(&*host, key);
    }
    if host.current_screen().is_some() || host.is_key_down("key.keyboard.f3") {
        return;
    }
    if press {
        systems::macros::on_key(host, key, modifiers);
        gui::open_if_bound(host, key);
    }
    modules::key_action(host, key, modifiers, press);
    if !press {
        modules::render::marker::key(&*host, key, modifiers);
    }
}

#[derive(Default)]
pub struct MeteorClient;

#[mod_api::horizon_mod]
impl Hooks for MeteorClient {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        // gives the entry in Options > Mods its Config button (`src/mixin/gui/open_config_screen.rs`)
        if let Err(e) = r.register_setting(mod_api::SettingSpec::toggle("config_screen", "Meteor Client", true)) {
            eprintln!("[meteor-client] Failed to register the config button: {e:?}");
        }
        modules::render::terrain::register_parts(r);
        modules::render::better_tooltips::register_parts(r);
        modules::render::trail::register_keys(r);
        r.register_key_mapping(
            mod_api::KeyRegistration::new(gui::OPEN_GUI, gui::OPEN_GUI_KEY)
                .label("key.meteor-client.open-gui")
                .category("key.category.meteor-client.meteor-client"),
        );
        r.register_key_mapping(
            mod_api::KeyRegistration::new(gui::OPEN_COMMANDS, gui::OPEN_COMMANDS_KEY)
                .label("key.meteor-client.open-commands")
                .category("key.category.meteor-client.meteor-client"),
        );
    }

    fn entity_move(&self, _: &dyn mod_api::LoopContext, event: &mut mod_api::EntityMoveEvent<'_>) -> Flow {
        motion::entity_move(event.entity, event.delta);
        Flow::Continue
    }

    fn screen_opening(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenOpeningEvent<'_>) -> Option<mod_api::ScreenOpening> {
        let mut cancel = false;
        modules::each_active(|m, b| cancel |= b.screen_opening(m, host, event.new.menu));
        cancel.then_some(mod_api::ScreenOpening::Cancel)
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, event: &mut mod_api::RenderFramePostEvent) {
        gui::apply(host);
        if host.local_player().is_some() && motion::me().is_some() {
            let frame = module::Frame { delta: event.elapsed.as_secs_f64(), partial: event.partial_tick };
            listeners::all().iter().filter_map(|l| l.frame).for_each(|f| f(host, frame));
            modules::each_active(|m, b| b.frame(m, &mut *host, frame));
        }
        modules::misc::inventory_tweaks::frame(host);
        modules::misc::packet_logger::frame(host);
        modules::misc::server_spoof::frame();
        modules::misc::notebot::frame(host);
        modules::render::blur::frame(host);
        modules::render::chams::frame();
        game::event_ends();
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        gui::multiplayer::draw_status(event);
        title_screen::render(host, event);
        gui::render(host, event);
    }

    fn screen_widgets(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenWidgetsEvent<'_>) {
        gui::multiplayer::buttons(host, event.screen, event.widgets);
        let scale = gui::gui_scale(host);
        let size = gui::window_size(host).map(|n| (n / scale).ceil() as f32);
        modules::misc::auto_reconnect::widgets(size, event.screen, event.widgets);
        gui::books::buttons(host, event.screen.id, event.widgets);
        modules::misc::inventory_tweaks::widgets(event.screen, event.widgets);
    }

    fn screen_widget_click(&self, _: &dyn ClientHost, event: &mut mod_api::ScreenWidgetClickEvent<'_>) -> Option<bool> {
        if let Some(taken) = modules::misc::inventory_tweaks::widget_click(event.id) {
            return Some(taken);
        }
        gui::multiplayer::clicked(event.id);
        modules::misc::auto_reconnect::clicked(event.id);
        gui::books::clicked(event.id);
        Some(true)
    }

    /// `hide-HUD`: no vanilla HUD behind the GUI.
    fn render_gui_pre(&self, host: &dyn ClientHost, _event: &mut mod_api::RenderGuiPreEvent) -> Flow {
        let hidden = gui::is_open(host) && gui::theme::get().hide_hud.get();
        if hidden || modules::render::zoom::hides_hud() { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_transparent_background(&self, host: &dyn ClientHost, _event: &mut mod_api::ScreenTransparentBackgroundEvent<'_>) -> Flow {
        let in_world = host.client_session().client_level().is_some();
        let hidden = in_world && modules::render::no_render::on(|v| &v.gui_background);
        if gui::is_open(host) || hidden { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if !gui::is_open(host) && modules::screen_press_with(host, &mouse_key(e.button), e.modifiers) {
            return Flow::Cancel;
        }
        if title_screen::clicked(host, &e.screen, e.button) {
            return Flow::Cancel;
        }
        gui::pressed(host, e.screen.mouse, e.button, e.modifiers)
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        gui::released(host, e.screen.mouse, e.button, e.modifiers)
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, _e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        if gui::is_open(host) { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if !gui::is_open(host) && gui::books::scrolled(e.screen.id, e.scroll[1]) {
            return Flow::Cancel;
        }
        gui::scrolled(host, e.scroll[1])
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        if !gui::is_open(host) && !e.repeat && modules::screen_press_with(host, e.key, e.modifiers) {
            return Flow::Cancel;
        }
        let flow = gui::key_pressed(host, e.key, e.repeat, e.modifiers);
        if matches!(flow, Flow::Cancel) || !modules::movement::guimove::takes_key(host, e.key) {
            return flow;
        }
        Flow::Cancel
    }

    fn screen_key_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyReleasedPreEvent<'_>) -> Flow {
        gui::key_released(host, e.key, e.modifiers)
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        gui::char_typed(host, e.c)
    }

    fn screen_closing(&self, host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        gui::closed(host);
    }

    fn client_setup(&self, host: &mut dyn ClientHost, _event: &mut mod_api::ClientSetupEvent) {
        settings::keybind::read_names(&*host);
        modules::register_all();
        commands::init();
        systems::load(host);
        eprintln!("[meteor-client] {} modules.", modules::all().len());
    }

    fn client_player_logging_in(&self, host: &mut dyn ClientHost, _event: &mut mod_api::ClientPlayerLoggingInEvent) {
        tick_rate::joined();
        systems::trackers::game_joined();
        modules::game_joined(host);
        systems::profiles::game_joined(host);
        title_screen::update_title(host);
        game::event_ends();
    }

    fn client_player_logging_out(&self, host: &mut dyn ClientHost, _event: &mut mod_api::ClientPlayerLoggingOutEvent) {
        systems::save();
        systems::waypoints::leave();
        modules::render::waypoints::forget_player();
        modules::game_left(host);
        client::forget_registries();
        commands::forget_tree();
        commands::info::game_left();
        title_screen::update_title(host);
        game::event_ends();
    }

    fn client_stopping(&self, _host: &mut dyn ClientHost, _event: &mut mod_api::ClientStoppingEvent) {
        systems::save();
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        pathing::settings::init(&*host);
        systems::trackers::tick();
        client::build_commands(&*host);
        modules::render::no_render::resolve_food(&*host);
        player_ops::run_soon();
        modules::apply_queued(host);
        interact::tick_start();
        modules::player::auto_respawn::tick(host);
        rotations::tick();
        mobs::tick();
        renderer::tick_blocks();
        commands::tick_pre(host);
        modules::render::better_tooltips::echest_tick(&*host);
        modules::misc::notebot::tick(&*host);
        modules::tick_pre(host);
        player_ops::run_right_click();
        interact::disarm();
        client::disarm();
        game::disarm();
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        systems::waypoints::sync(&*host);
        modules::render::waypoints::note_player(&*host);
        modules::render::time_changer::restore_tick();
        modules::render::weather_changer::restore_tick();
        let now = screen_id(host);
        if SCREEN.with_borrow(|s| *s != now) {
            SCREEN.set(now.clone());
            keys::screen_changed(&*host);
            if let Some(id) = &now {
                if host.local_player().is_some() {
                    modules::release_held(host);
                }
                modules::each_active(|m, b| b.screen_opened(m, &mut *host, id));
            }
        }
        gui::open_commands_tick(host);
        modules::combat::auto_log::health_listener(host);
        listeners::all().iter().filter_map(|l| l.tick_post).for_each(|f| f(host));
        modules::each_active(|m, b| b.tick_post(m, &mut *host));
        commands::tick_post(host);
        file_dialog::tick(host);
        modules::misc::better_chat::tick(host);
        modules::misc::auto_reconnect::tick(host);
        modules::movement::elytra_fly::on_tick_post();
        modules::render::zoom::tick(host);
        interact::tick_end(host);

        // RainbowColors.onTick
        let mut rainbow = RAINBOW.get();
        rainbow.step(systems::config::get().rainbow_speed.get() / 100.0);
        RAINBOW.set(rainbow);
        let config = systems::config::get();
        config.settings.update_rainbow(rainbow.rgb);
        gui::theme::get().settings.update_rainbow(rainbow.rgb);
        for m in modules::active() {
            m.settings.update_rainbow(rainbow.rgb);
        }
        modules::render::marker::update_rainbow(rainbow.rgb);
        systems::hud::get().update_rainbow(rainbow.rgb);
        systems::hud::get().tick(&*host);
        modules::apply_queued(host);
        client::disarm();
        interact::disarm();
        game::disarm();
    }

    fn play_sound(&self, _: &dyn mod_api::LoopContext, event: &mut mod_api::PlaySoundEvent<'_>) {
        modules::misc::sound_blocker::play_sound(event);
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut mod_api::InputKeyEvent<'_>) {
        if event.action != KeyAction::Repeat {
            utils::key_event(event.key, event.action == KeyAction::Press);
        }
        commands::player::spectate_input(host);
        systems::hud::get().key(event.key, event.action);
        modules::each_active(|m, b| b.key(m, &mut *host, event));
        if event.action != KeyAction::Repeat {
            input(host, event.key, event.modifiers, event.action == KeyAction::Press);
        }
        game::event_ends();
    }

    fn mouse_button_pre(&self, host: &mut dyn ClientHost, event: &mut mod_api::MouseButtonPreEvent) -> Flow {
        let key = mouse_key(event.button);
        utils::key_event(&key, event.pressed);
        if commands::player::spectate_input(host) {
            game::event_ends();
            return Flow::Cancel;
        }
        systems::hud::get().key(&key, if event.pressed { KeyAction::Press } else { KeyAction::Release });
        let mut cancelled = false;
        modules::each_active(|m, b| {
            b.mouse_button(m, &mut *host, &key, event.pressed);
            cancelled |= b.mouse_click(m, &mut *host, &key, event.pressed);
        });
        input(host, &key, 0, event.pressed);
        game::event_ends();
        if cancelled { Flow::Cancel } else { Flow::Continue }
    }

    /// `Minecraft.handleKeybinds` reads the held keys after the tick's clicks; Horizon reads them
    /// before, so a key a module moved in between is read again here.
    fn client_click_input(&self, host: &mut dyn ClientHost, e: &mut mod_api::ClientClickInputEvent) -> Option<mod_api::ClickInput> {
        // MinecraftMixin.handleKeybindsInjectStopUsingItem: `while (keyUse.consumeClick());`
        if !e.held_repeat && modules::player::multitask::attacking_entities() && host.local_item_use().is_some() {
            let mut input = e.vanilla;
            input.use_clicks = 0;
            return Some(input);
        }
        if !e.held_repeat || !player_ops::take_keys_set() {
            return None;
        }
        let down = |key: &str| host.mapping(key).ok().flatten().is_some_and(|k| k.down);
        let mut input = e.vanilla;
        (input.attack_down, input.use_down) = (down("key.attack"), down("key.use"));
        Some(input)
    }

    fn client_chat(&self, host: &mut dyn ClientHost, event: &mut mod_api::ClientChatEvent<'_>) -> Flow {
        let command = commands::from_chat(host, event.message);
        if command {
            game::event_ends();
            return Flow::Cancel;
        }
        if chat::is_path_command(event.message) {
            game::event_ends();
            return Flow::Continue;
        }
        let (message, cancel) = (&mut *event.message, &mut event.cancelled);
        modules::each_active(|m, b| b.send_message(m, &mut *host, message, cancel));
        game::event_ends();
        if event.cancelled { Flow::Cancel } else { Flow::Continue }
    }

    fn client_packet(&self, host: &mut dyn ClientHost, event: &mut mod_api::ClientPacketEvent<'_>) {
        modules::each_active(|m, b| b.packet_receive(m, &mut *host, event));
    }

    fn client_packet_send(&self, host: &dyn ClientHost, event: &mut mod_api::ClientPacketSendEvent<'_>) -> Flow {
        let mut flow = Flow::Continue;
        if event.packet.id.to_string() == "minecraft:attack" && game::take_cancelled_attack() {
            flow = Flow::Cancel;
        }
        if event.packet.id.to_string() == "minecraft:set_carried_item" {
            modules::combat::kill_aura::carried_item_sent();
            modules::combat::crystal_aura::carried_item_sent();
        }
        modules::each_active(|m, b| {
            if matches!(b.packet_send(m, host, event), Flow::Cancel) {
                flow = Flow::Cancel;
            }
        });
        flow
    }

    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
        utils::note_hud_hidden(event.gui_hidden);
        if !DRAWN_2D.replace(false) {
            render_2d(host, &mut *event.batch);
        }
    }

    fn register_gui_layers(&self, _: &mod_api::RegistrationContext, event: &mut mod_api::RegisterGuiLayersEvent<'_>) {
        event.layers.push(mod_api::GuiLayer { id: LAYER_2D.to_owned(), placement: mod_api::GuiLayerPlacement::BelowAll });
    }

    fn gui_layer_draw(&self, host: &dyn ClientHost, event: &mut mod_api::GuiLayerDrawEvent<'_>) {
        if event.layer == LAYER_2D {
            render_2d_below(host, &mut *event.draw);
        }
    }

    /// The layers are not drawn while F1 hides the HUD.
    fn screen_render_pre(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPreEvent<'_>) -> Flow {
        render_2d_below(host, &mut *event.draw);
        Flow::Continue
    }

    fn client_break_progress(&self, _: &mut dyn ClientHost, e: &mut mod_api::ClientBreakProgressEvent) {
        hud::note_destruction(e.breaker, [e.pos.x, e.pos.y, e.pos.z], e.progress);
    }

    fn sky_environment(&self, host: &dyn ClientHost, e: &mut mod_api::SkyEnvironmentEvent) {
        let (day_time, rain, thunder) = (&mut e.day_time, &mut e.rain, &mut e.thunder);
        modules::each_active(|m, b| b.sky_environment(m, host, day_time, rain, thunder));
    }

    fn entity_outline(&self, host: &dyn ClientHost, e: &mut mod_api::EntityOutlineEvent<'_>) {
        let (id, kind, outline) = (e.entity_id, e.kind, &mut *e.outline);
        // `isCurrentlyGlowing`, which ESP's own glow does not ask
        if modules::render::no_render::on(|v| &v.glowing) {
            *outline = None;
        }
        modules::each_active(|m, b| b.entity_outline(m, host, id, kind, outline));
    }

    fn tab_list_latency_width(&self, host: &dyn ClientHost, e: &mut mod_api::TabListLatencyWidthEvent) {
        let width = &mut e.width;
        modules::each_active(|m, b| b.tab_list_latency_width(m, host, width));
    }

    fn tab_list_latency_draw(&self, _: &dyn ClientHost, e: &mut mod_api::TabListLatencyDrawEvent<'_>) -> mod_api::Flow {
        let (latency, bounds) = (e.latency_ms, e.bounds);
        let mut cancel = false;
        modules::each_active(|m, b| cancel |= b.tab_list_latency_draw(m, latency, bounds));
        if cancel { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }


    fn player_turn(&self, _: &dyn ClientHost, e: &mut mod_api::PlayerTurnEvent) -> mod_api::Flow {
        let (xo, yo) = (e.xo, e.yo);
        let mut cancel = false;
        modules::each_active(|m, b| cancel |= b.player_turn(m, xo, yo));
        if cancel { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }

    fn camera_pose(&self, _: &dyn ClientHost, e: &mut mod_api::CameraPoseEvent<'_>) {
        let (partial, position, yaw, pitch) = (e.partial, &mut *e.position, &mut e.yaw, &mut e.pitch);
        modules::each_active(|m, b| b.camera_pose(m, partial, position, yaw, pitch));
    }

    fn camera_detached(&self, _: &dyn ClientHost, _: &mut mod_api::CameraDetachedEvent) -> Option<bool> {
        let mut detached = false;
        modules::each_active(|m, b| detached |= b.camera_detached(m));
        detached.then_some(true)
    }

    fn render_hand(&self, _: &dyn ClientHost, _: &mut mod_api::RenderHandEvent<'_, '_>) -> mod_api::Flow {
        let mut cancel = false;
        modules::each_active(|m, b| cancel |= b.render_hand(m));
        cancel |= modules::render::zoom::hides_hands();
        if cancel { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }

    fn render_tooltip_gather_components(&self, _: &dyn ClientHost, e: &mut mod_api::RenderTooltipGatherComponentsEvent<'_>) -> mod_api::Flow {
        modules::render::better_tooltips::one_bundle(e.elements);
        mod_api::Flow::Continue
    }

    fn mouse_scrolling(&self, host: &mut dyn ClientHost, e: &mut mod_api::MouseScrollingEvent) -> mod_api::Flow {
        let scroll = e.scroll[1];
        let mut cancel = false;
        modules::each_active(|m, b| cancel |= b.mouse_scrolling(m, &*host, scroll));
        if cancel { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }

    fn biome_colors(&self, _: &dyn ClientHost, e: &mut mod_api::BiomeColorsEvent<'_>) {
        use modules::world::ambience::{FOLIAGE, GRASS, WATER};
        for (set, color) in [(&GRASS, &mut e.colors.grass), (&FOLIAGE, &mut e.colors.foliage), (&WATER, &mut e.colors.water)] {
            if let Some(c) = set.rgb() {
                *color = c;
            }
        }
    }

    fn register_block_tint_sources(
        &self,
        _: &mod_api::RegistrationContext,
        e: &mut mod_api::RegisterBlockTintSourcesEvent<'_>,
    ) {
        use modules::world::ambience::Leaves;
        for (color, block) in [(0x61_9961, "minecraft:spruce_leaves"), (0x80_A755, "minecraft:birch_leaves")] {
            e.sources.register(vec![mod_api::TintLayer::Source(std::sync::Arc::new(Leaves(color)))], vec![block.into()]);
        }
    }

    fn compute_fog_color(&self, _: &dyn ClientHost, e: &mut mod_api::ComputeFogColorEvent<'_>) {
        if let Some([r, g, b, _]) = modules::world::ambience::FOG.floats() {
            *e.rgb = [r, g, b];
        }
    }

    fn compute_cloud_color(&self, _: &dyn ClientHost, e: &mut mod_api::ComputeCloudColorEvent<'_>) {
        use modules::world::ambience::{CLOUD, END_SKY};
        if END_SKY.rgb().is_some() {
            e.color[3] = 0.0;
        } else if let Some(c) = CLOUD.floats() {
            *e.color = c;
        }
    }

    fn compute_fov_modifier(&self, _: &dyn ClientHost, e: &mut mod_api::ComputeFovModifierEvent<'_>) {
        let modifier = &mut e.modifier;
        modules::each_active(|m, b| b.fov_modifier(m, modifier));
        modules::render::zoom::modify_fov(modifier);
    }

    fn tick_target_millis(&self, _: &dyn ClientHost, e: &mut mod_api::TickTargetMillisEvent) {
        let multiplier = modules::world::timer::multiplier();
        if multiplier != modules::world::timer::OFF {
            e.millis /= multiplier as f32;
        }
    }

    fn add_section_geometry(&self, _: &mod_api::RegistrationContext, e: &mut mod_api::AddSectionGeometryEvent<'_>) {
        e.renderers.register(std::sync::Arc::new(modules::render::terrain::Faces));
    }

    fn camera_distance(&self, _: &dyn ClientHost, event: &mut mod_api::CameraDistanceEvent<'_>) {
        modules::each_active(|m, b| b.camera_distance(m, &mut event.distance));
    }

    fn item_icon_draw(&self, host: &dyn ClientHost, event: &mut mod_api::ItemIconDrawEvent<'_>) -> Flow {
        let (stack, at) = (event.stack, event.at);
        modules::each_active(|m, b| b.item_icon(m, host, stack.item(), at, &mut *event.draw));
        Flow::Continue
    }

    fn customize_boss_event_progress(&self, _: &dyn ClientHost, event: &mut mod_api::CustomizeBossEventProgressEvent<'_>) -> Flow {
        if let Some(spacing) = modules::render::boss_stack::spacing() {
            // Meteor replaces the 9 of vanilla's `10 + 9`
            event.increment = 10 + spacing;
        }
        Flow::Continue
    }

    fn client_block_changed(&self, host: &dyn ClientHost, event: &mut mod_api::ClientBlockChangedEvent<'_>) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        modules::each_active(|m, b| b.block_changed(m, host, pos));
    }

    fn client_http_response(&self, host: &mut dyn ClientHost, event: &mut mod_api::ClientHttpResponseEvent<'_>) {
        let body = match event.outcome {
            mod_api::HttpOutcome::Response { status: 200, body } => Some(String::from_utf8_lossy(body)),
            _ => None,
        };
        if !commands::items::name_history(host, event.token, body.as_deref())
            && !title_screen::response(event.token, &event.outcome)
            && !systems::friends::response(host, event.token, &event.outcome)
        {
            modules::render::entity_owner::response(event.token, event.outcome);
        }
    }

    fn client_chunk_load(&self, host: &mut dyn ClientHost, event: &mut mod_api::ClientChunkLoadEvent<'_>) {
        let chunk = event.chunk;
        modules::each_active(|m, b| b.chunk_load(m, host, chunk));
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
        modules::each_active(|m, b| b.item_tooltip(m, host, event));
    }

    fn block_highlight(&self, _: &dyn ClientHost, _: &mut mod_api::BlockHighlightEvent) -> Flow {
        let mut hide = false;
        modules::each_active(|_, b| hide |= b.hides_block_outline());
        if hide { Flow::Cancel } else { Flow::Continue }
    }

    fn gui_layer_pre(&self, _: &dyn ClientHost, e: &mut mod_api::GuiLayerPreEvent<'_>) -> Flow {
        use modules::render::no_render::{Values, on};
        let pick: fn(&Values) -> &settings::Setting<bool> = match e.layer {
            "minecraft:boss_overlay" => |v| &v.boss_bar,
            "minecraft:scoreboard_sidebar" => |v| &v.scoreboard,
            "minecraft:crosshair" => |v| &v.crosshair,
            "minecraft:title" => |v| &v.title,
            "minecraft:selected_item_name" => |v| &v.held_item_name,
            "minecraft:effects" => |v| &v.potion_icons,
            _ => return Flow::Continue,
        };
        if on(pick) { Flow::Cancel } else { Flow::Continue }
    }

    fn extract_block_screen_effect(&self, _: &dyn ClientHost, e: &mut mod_api::ExtractBlockScreenEffectEvent) -> Flow {
        use modules::render::no_render::on;
        let hide = match e.effect {
            mod_api::BlockScreenEffect::Fire => on(|v| &v.fire_overlay),
            mod_api::BlockScreenEffect::Water => on(|v| &v.liquid_overlay),
            _ => on(|v| &v.in_wall_overlay),
        };
        if hide { Flow::Cancel } else { Flow::Continue }
    }

    fn render_weather(&self, _: &mut dyn ClientHost, _: &mut mod_api::RenderWeatherEvent<'_>) -> Flow {
        if modules::render::no_render::on(|v| &v.weather) { Flow::Cancel } else { Flow::Continue }
    }

    fn tick_weather_effects(&self, _: &mut dyn ClientHost, _: &mut mod_api::TickWeatherEffectsEvent<'_>) -> Flow {
        if modules::render::no_render::on(|v| &v.weather) { Flow::Cancel } else { Flow::Continue }
    }

    fn render_living_pre(&self, host: &dyn ClientHost, e: &mut mod_api::RenderLivingPreEvent<'_>) -> Flow {
        use modules::render::no_render::{listed, on};
        if fakes::hidden(host, e.entity.id) || listed(|v| &v.entities, e.entity.kind) || (e.entity.death_time > 0 && on(|v| &v.dead_entities)) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn render_name_tag(&self, host: &dyn ClientHost, e: &mut mod_api::RenderNameTagEvent<'_>) {
        if modules::render::no_render::on(|v| &v.nametags)
            || (e.kind == "minecraft:player" && modules::render::nametags::replaces_player(host, e.entity_id))
        {
            e.visible = false;
        }
    }

    fn render_worn_equipment(&self, _: &dyn ClientHost, e: &mut mod_api::RenderWornEquipmentEvent<'_>) {
        // only what players wear (`AvatarRenderState`)
        if e.entity.kind == "minecraft:player" && modules::render::no_render::on(|v| &v.armor) {
            use mod_api::{EquipmentRenderPart as Part, EquipmentRenderSlot as Slot};
            for slot in [Slot::Head, Slot::Chest, Slot::Legs, Slot::Feet] {
                e.equipment.hide(slot, Part::Base);
            }
        }
    }

    fn client_particle_added(&self, _: &dyn mod_api::LoopContext, e: &mut mod_api::ClientParticleAddedEvent<'_>) -> Flow {
        use modules::render::no_render::on;
        let ty = e.options.ty;
        let is = |id: &str| mod_api::__private::particle_named_key(id) == Some(ty);
        let firework = is("minecraft:firework") || is("minecraft:flash");
        if modules::render::no_render::any_listed(|v| &v.particles, is)
            || (is("minecraft:rain") && on(|v| &v.weather))
            || (is("minecraft:item")
                && on(|v| &v.eating_particles)
                && e.options.item_stack.as_ref().is_some_and(|s| modules::render::no_render::is_food(s.item())))
            || (firework && on(|v| &v.firework_explosions))
        {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn render_fog(&self, _: &dyn ClientHost, e: &mut mod_api::RenderFogEvent<'_>) {
        if modules::render::no_render::on(|v| &v.fog) {
            let far = 1_000_000.0;
            e.fog.environmental_start = far;
            e.fog.environmental_end = far * 2.0;
            e.fog.render_distance_start = far;
            e.fog.render_distance_end = far * 2.0;
        }
    }

    fn submit_custom_geometry(&self, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        modules::render::zoom::frame();
        modules::each_active(|m, b| b.render_3d(m, host, event));
        let mut blocks = renderer::Renderer3D::default();
        renderer::ticking_blocks(&mut blocks, event.view.partial_tick);
        blocks.flush(&mut *event.draw);
    }
}
