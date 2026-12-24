//! `systems.modules.combat.AutoCity`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, ShapeMode, rgba};
use crate::settings::{Setting, Settings, boolean, color, double};
use crate::utils::{self, SortPriority};
use crate::{game, interact, inv, place, player, rotations};
use mod_api::{ClientHost, EntityRef};

crate::meteor_enum! {
    pub enum SwitchMode { Normal => "Normal", Silent => "Silent" }
}

struct AutoCity {
    target_range: Setting<f64>,
    break_range: Setting<f64>,
    switch_mode: Setting<SwitchMode>,
    support: Setting<bool>,
    place_range: Setting<f64>,
    rotate: Setting<bool>,
    chat_info: Setting<bool>,
    swing_hand: Setting<bool>,
    render_block: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    side: Setting<Color>,
    line: Setting<Color>,
    target: Option<EntityRef>,
    name: Option<String>,
    target_pos: Option<[i32; 3]>,
    pick: i32,
    progress: f32,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "auto-city", "Automatically mine blocks next to someone's feet."),
        AutoCity::new,
    );
}

fn distance_to(host: &dyn ClientHost, pos: [i32; 3]) -> f64 {
    utils::squared_distance(player::position(host), pos.map(f64::from))
}

impl AutoCity {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let r = settings.group("Render");
        let target_range =
            g.add(double("target-range", "The radius in which players get targeted.", 5.5).min(0).slider_max(7));
        let break_range = g.add(
            double("break-range", "How close a block must be to you to be considered.", 4.5).min(0).slider_max(6),
        );
        let switch_mode =
            g.add(SwitchMode::setting("switch-mode", "How to switch to a pickaxe.", SwitchMode::Normal));
        let support = g.add(boolean(
            "support",
            "If there is no block below a city block it will place one before mining.",
            true,
        ));
        let on = support.clone();
        let place_range = g.add(
            double("place-range", "How far away to try and place a block.", 4.5)
                .min(0)
                .slider_max(6)
                .visible(move || on.get()),
        );
        let rotate = g.add(boolean("rotate", "Automatically rotates you towards the city block.", true));
        let chat_info =
            g.add(boolean("chat-info", "Whether the module should send messages in chat.", true));
        let swing_hand = r.add(boolean("swing-hand", "Whether to render your hand swinging.", false));
        let render_block = r.add(boolean("render-block", "Whether to render the block being broken.", true));
        let on = render_block.clone();
        let shape_mode = r.add(
            ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both).visible(move || on.get()),
        );
        let (on, mode) = (render_block.clone(), shape_mode.clone());
        let side = r.add(
            color("side-color", "The side color of the rendering.", rgba(225, 0, 0, 75))
                .visible(move || on.get() && mode.get().sides()),
        );
        let (on, mode) = (render_block.clone(), shape_mode.clone());
        let line = r.add(
            color("line-color", "The line color of the rendering.", rgba(225, 0, 0, 255))
                .visible(move || on.get() && mode.get().lines()),
        );
        AutoCity {
            target_range,
            break_range,
            switch_mode,
            support,
            place_range,
            rotate,
            chat_info,
            swing_hand,
            render_block,
            shape_mode,
            side,
            line,
            target: None,
            name: None,
            target_pos: None,
            pick: -1,
            progress: 0.0,
        }
    }

    /// The hotbar's pickaxe, or the message and the end of the module.
    fn find_pick(&mut self, m: &Module, host: &mut dyn ClientHost) -> bool {
        let is = |s: Option<&mod_api::ItemStack>| {
            inv::is(host, s, "minecraft:diamond_pickaxe") || inv::is(host, s, "minecraft:netherite_pickaxe")
        };
        let pick = inv::find(host, &is);
        self.pick = pick.slot;
        if !pick.is_hotbar() {
            m.error(host, "No pickaxe found... disabling.");
            m.queue_toggle();
        }
        pick.is_hotbar()
    }

    fn mine(&self, host: &mut dyn ClientHost, pos: [i32; 3], done: bool) {
        let silent = self.switch_mode.get() == SwitchMode::Silent;
        inv::swap(host, self.pick, silent);
        if self.rotate.get() {
            let (yaw, pitch) = interact::angles_to(host, pos).unwrap_or_default();
            rotations::rotate(yaw, pitch, 0);
        }
        let face = interact::direction(host, pos);
        if !done {
            interact::destroy_action(pos, face, 0);
        }
        interact::destroy_action(pos, face, 3);
        game::attack_swing(false, game::SwingMode::of(self.swing_hand.get()));
        if silent {
            inv::swap_back(host);
        }
    }
}

impl Behaviour for AutoCity {
    fn on_activate(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let range = self.target_range.get();
        self.target = player::player_target(host, range, SortPriority::ClosestAngle);
        self.name = self.target.map(|t| utils::entity_name(host, t));
        if player::is_bad_target(host, self.target, range) {
            if self.chat_info.get() {
                m.error(host, "Couldn't find a target, disabling.");
            }
            m.queue_toggle();
            return;
        }
        self.target_pos = self.target.and_then(|t| player::city_block(host, t));
        let near = |p: &[i32; 3]| distance_to(host, *p) <= self.break_range.get().powi(2);
        let Some(pos) = self.target_pos.filter(near) else {
            if self.chat_info.get() {
                m.error(host, "Couldn't find a good block, disabling.");
            }
            m.queue_toggle();
            return;
        };
        if self.support.get() {
            let below = player::add(pos, [0, -1, 0]);
            if distance_to(host, below) <= self.place_range.get().powi(2) {
                let obsidian = inv::find_item_in_hotbar(host, &["minecraft:obsidian"]);
                place::place_at(host, below, obsidian, self.rotate.get().then_some(0), true, true, true);
            }
        }
        if !self.find_pick(m, host) {
            return;
        }
        self.progress = 0.0;
        self.mine(host, pos, false);
    }

    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.target = None;
        self.name = None;
        self.target_pos = None;
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let bad = player::is_bad_target(host, self.target, self.target_range.get());
        let (false, Some(pos)) = (bad, self.target_pos) else {
            m.queue_toggle();
            return;
        };
        if distance_to(host, pos) > self.break_range.get().powi(2) {
            if self.chat_info.get() {
                m.error(host, "Couldn't find a target, disabling.");
            }
            m.queue_toggle();
            return;
        }
        if self.progress < 1.0 {
            if !self.find_pick(m, host) {
                return;
            }
            self.progress += interact::break_delta(self.pick as u8, pos);
            if self.progress < 1.0 {
                return;
            }
        }
        self.mine(host, pos, true);
        m.queue_toggle();
    }

    fn render_3d(&mut self, _m: &Module, _host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let Some(pos) = self.target_pos.filter(|_| self.render_block.get()) else { return };
        let mut r = Renderer3D::default();
        r.block(pos, self.side.get(), self.line.get(), self.shape_mode.get(), 0);
        r.flush(&mut *event.draw);
    }

    fn info_string(&self) -> Option<String> {
        self.name.clone()
    }
}
