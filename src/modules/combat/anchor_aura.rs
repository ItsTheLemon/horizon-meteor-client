//! `systems.modules.combat.AnchorAura`.
use super::hole_filler::BLOCK_ITERATOR;
use super::surround::replaceable;
use crate::module::{Behaviour, Category, Info, Module};
use crate::player::{DIRECTIONS, add, center};
use crate::renderer::{Color, Renderer3D, ShapeMode, rgba};
use crate::settings::{Setting, Settings, boolean, color, double, int};
use crate::utils::{self, SortPriority};
use crate::{damage, game, interact, inv, place, player, rotations};
use mod_api::{ClientHost, EntityRef};

const ANCHOR: &str = "minecraft:respawn_anchor";

struct AnchorAura {
    target_range: Setting<f64>,
    target_priority: Setting<SortPriority>,
    min_damage: Setting<f64>,
    max_self_damage: Setting<f64>,
    anti_suicide: Setting<bool>,
    swap_back: Setting<bool>,
    rotate: Setting<bool>,
    place: Setting<bool>,
    place_delay: Setting<i32>,
    place_range: Setting<f64>,
    place_walls_range: Setting<f64>,
    air_place: Setting<bool>,
    charge_delay: Setting<i32>,
    break_delay: Setting<i32>,
    break_range: Setting<f64>,
    break_walls_range: Setting<f64>,
    pause_on_use: Setting<bool>,
    pause_on_mine: Setting<bool>,
    pause_on_ca: Setting<bool>,
    swing: Setting<bool>,
    render: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    side: Setting<Color>,
    line: Setting<Color>,
    best_break: [i32; 3],
    render_pos: Option<[i32; 3]>,
    place_delay_left: i32,
    charge_delay_left: i32,
    break_delay_left: i32,
    target: Option<EntityRef>,
    name: Option<String>,
    /// Whether the block iterator has a callback of this tick.
    registered: bool,
    glowstone: inv::Found,
}

pub fn register() {
    crate::modules::add(
        Info::new(
            Category::Combat,
            "anchor-aura",
            "Automatically places and breaks Respawn Anchors to harm entities.",
        ),
        AnchorAura::new,
    );
}

impl AnchorAura {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let p = settings.group("Place");
        let b = settings.group("Break");
        let pause = settings.group("Pause");
        let r = settings.group("Render");
        let target_range =
            g.add(double("target-range", "Range in which to target players.", 10.0).min(0).slider_max(16));
        let target_priority = g.add(SortPriority::setting(
            "target-priority",
            "How to select the player to target.",
            SortPriority::LowestHealth,
        ));
        let min_damage =
            g.add(double("min-damage", "The minimum damage to inflict on your target.", 7.0).min(0).slider_max(36));
        let max_self_damage =
            g.add(double("max-self-damage", "The maximum damage to inflict on yourself.", 7.0).min(0).slider_max(36));
        let anti_suicide =
            g.add(boolean("anti-suicide", "Will not place and break anchors if they will kill you.", true));
        let swap_back =
            g.add(boolean("swap-back", "Switches to your previous slot after using anchors.", true));
        let rotate =
            g.add(boolean("rotate", "Rotates server-side towards the anchors being placed/broken.", true));
        let place = p.add(boolean("place", "Allows Anchor Aura to place anchors.", true));
        let on = |x: &Setting<bool>| {
            let x = x.clone();
            move || x.get()
        };
        let place_delay = p.add(
            int("place-delay", "The tick delay between placing anchors.", 5).range(0, 10).visible(on(&place)),
        );
        let place_range = p.add(
            double("place-range", "The range at which anchors can be placed.", 4.0).range(0, 6).visible(on(&place)),
        );
        let place_walls_range = p.add(
            double("walls-range", "Range in which to place anchors when behind blocks.", 4.0)
                .range(0, 6)
                .visible(on(&place)),
        );
        let air_place = p.add(
            boolean("air-place", "Allows Anchor Aura to place anchors in the air.", true).visible(on(&place)),
        );
        let charge_delay =
            b.add(int("charge-delay", "The tick delay it takes to charge anchors.", 1).range(0, 10));
        let break_delay = b.add(int("break-delay", "The tick delay it takes to break anchors.", 1).range(0, 10));
        let break_range =
            b.add(double("break-range", "Range in which to break anchors.", 4.5).min(0).slider_max(6));
        let break_walls_range = b.add(
            double("walls-range", "Range in which to break anchors when behind blocks.", 4.5).min(0).slider_max(6),
        );
        let pause_on_use = pause.add(boolean("pause-on-use", "Pauses while using an item.", true));
        let pause_on_mine = pause.add(boolean("pause-on-mine", "Pauses while mining blocks.", true));
        let pause_on_ca = pause.add(boolean("pause-on-CA", "Pauses while Crystal Aura is placing.", true));
        let swing = r.add(boolean("swing", "Whether to swing your hand client-side.", true));
        let render = r.add(boolean("render", "Renders the block where it is placing an anchor.", true));
        let shape_mode = r.add(
            ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both).visible(on(&render)),
        );
        let (shown, mode) = (on(&render), shape_mode.clone());
        let side = r.add(
            color("side-color", "The side color for positions to be placed.", rgba(15, 255, 211, 41))
                .visible(move || shown() && mode.get().sides()),
        );
        let (shown, mode) = (on(&render), shape_mode.clone());
        let line = r.add(
            color("line-color", "The line color for positions to be placed.", rgba(15, 255, 211, 255))
                .visible(move || shown() && mode.get().lines()),
        );
        AnchorAura {
            target_range,
            target_priority,
            min_damage,
            max_self_damage,
            anti_suicide,
            swap_back,
            rotate,
            place,
            place_delay,
            place_range,
            place_walls_range,
            air_place,
            charge_delay,
            break_delay,
            break_range,
            break_walls_range,
            pause_on_use,
            pause_on_mine,
            pause_on_ca,
            swing,
            render,
            shape_mode,
            side,
            line,
            best_break: [0; 3],
            render_pos: None,
            place_delay_left: 0,
            charge_delay_left: 0,
            break_delay_left: 0,
            target: None,
            name: None,
            registered: false,
            glowstone: inv::Found { slot: -1, count: 0 },
        }
    }

    fn should_pause(&self, host: &dyn ClientHost) -> bool {
        (self.pause_on_use.get() && player::is_using_item(host))
            || (self.pause_on_mine.get() && game::is_destroying())
            || (self.pause_on_ca.get() && super::crystal_aura_places())
    }

    /// The best places to put an anchor and to blow one up: damage and position.
    fn scan(&self, host: &dyn ClientHost, me: EntityRef, target: EntityRef) -> [(f32, [i32; 3]); 2] {
        let range = self.place_range.get().max(self.break_range.get()).ceil() as i32;
        let mut best = [(0.0_f32, [0; 3]); 2];
        let health = player::total_health(host);
        utils::block_iterator(host, range, range, |pos, _| {
            let placing = player::block_id(host, pos) != ANCHOR;
            if placing && !self.place.get() {
                return;
            }
            let (base, walls) = if placing {
                (&self.place_range, &self.place_walls_range)
            } else {
                (&self.break_range, &self.break_walls_range)
            };
            let at = center(pos);
            if super::out_of_range(host, pos, at, base.get(), walls.get()) {
                return;
            }
            if placing {
                if !place::can_place(host, pos, true) {
                    return;
                }
                if !self.air_place.get() && DIRECTIONS.iter().all(|&d| replaceable(host, add(pos, d))) {
                    return;
                }
            }
            let own = damage::anchor(host, me, at);
            let dealt = damage::anchor(host, target, at);
            let best = &mut best[usize::from(!placing)];
            if f64::from(dealt) >= self.min_damage.get()
                && dealt > best.0
                && (!self.anti_suicide.get()
                    || (f64::from(own) <= self.max_self_damage.get() && health - own > 0.0))
            {
                *best = (dealt, pos);
            }
        });
        best
    }

    /// `doInteract`: charges the anchor, and explodes a charged one.
    fn interact(&mut self, host: &mut dyn ClientHost) {
        let pos = self.best_break;
        let state = host.client_session().client_level().and_then(|l| l.block_state(host, pos));
        let Some(state) = state.filter(|_| player::block_id(host, pos) == ANCHOR) else { return };
        // the default state is the one without a charge
        let empty = host.block_key(ANCHOR).and_then(|b| host.block_state_default(b)) == Some(state);
        let mut charged = !empty;
        let swap_back = self.swap_back.get();
        let swing = self.swing.get();
        if !charged {
            self.charge_delay_left += 1;
            if self.charge_delay_left > self.charge_delay.get() {
                if !self.glowstone.found() {
                    return;
                }
                inv::swap(host, self.glowstone.slot, swap_back);
                place::interact_inside(pos, interact::direction(host, pos), center(pos), false, swing);
                self.charge_delay_left = 0;
                charged = true;
            }
        }
        if charged {
            self.break_delay_left += 1;
            if self.break_delay_left > self.break_delay.get() {
                let other = inv::find_in_hotbar(host, &|s| !inv::is(host, s, "minecraft:glowstone"));
                if !other.found() {
                    return;
                }
                inv::swap(host, other.slot, swap_back);
                place::interact_inside(pos, interact::direction(host, pos), center(pos), false, swing);
                self.break_delay_left = 0;
                // gone on the client at once, so nothing is placed against it
                game::clear_block(pos);
            }
        }
        if swap_back {
            inv::swap_back(host);
        }
    }
}

impl Behaviour for AnchorAura {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.render_pos = None;
        self.place_delay_left = self.place_delay.get();
        self.charge_delay_left = 0;
        self.break_delay_left = 0;
        self.target = None;
        self.name = None;
        self.registered = false;
    }

    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.render_pos = None;
    }

    fn tick_priorities(&self) -> &'static [i32] {
        &[0, BLOCK_ITERATOR]
    }

    fn tick_pre_at(&mut self, m: &Module, host: &mut dyn ClientHost, priority: i32) {
        if priority == 0 {
            self.registered = false;
            let dimension = host.client_session().client_level().and_then(|l| l.dimension().id(host));
            if dimension.is_some_and(|d| d.to_string() == "minecraft:the_nether") {
                m.error(host, "You can't blow up respawn anchors in this dimension, disabling.");
                m.queue_toggle();
                return;
            }
            if self.should_pause(host) {
                self.render_pos = None;
                return;
            }
            let range = self.target_range.get();
            if player::is_bad_target(host, self.target, range) {
                self.render_pos = None;
                self.target = player::player_target(host, range, self.target_priority.get());
                self.name = self.target.map(|t| utils::entity_name(host, t));
                if player::is_bad_target(host, self.target, range) {
                    return;
                }
            }
            self.registered = true;
            return;
        }
        if !std::mem::take(&mut self.registered) {
            return;
        }
        let (Some(me), Some(target)) = (utils::me(host), self.target) else { return };
        let [to_place, to_break] = self.scan(host, me, target);
        self.render_pos = None;
        let anchor = inv::find_item_in_hotbar(host, &[ANCHOR]);
        self.glowstone = inv::find_item_in_hotbar(host, &["minecraft:glowstone"]);
        if to_break.0 > 0.0 {
            self.best_break = to_break.1;
            self.render_pos = Some(to_break.1);
            if self.rotate.get() {
                let (yaw, pitch) = interact::angles_to(host, to_break.1).unwrap_or_default();
                rotations::rotate_with(yaw, pitch, 40, false, Some(rotations::call("anchor-aura", 0)));
            } else {
                self.interact(host);
            }
        } else if to_place.0 > 0.0 && self.place.get() && anchor.found() && self.glowstone.found() {
            self.render_pos = Some(to_place.1);
            self.place_delay_left += 1;
            if self.place_delay_left <= self.place_delay.get() {
                return;
            }
            let rotate = self.rotate.get().then_some(50);
            place::place_at(host, to_place.1, anchor, rotate, self.swing.get(), false, self.swap_back.get());
            self.place_delay_left = 0;
        }
    }

    fn rotated(&mut self, _m: &Module, host: &mut dyn ClientHost, _tag: i32) {
        self.interact(host);
    }

    fn render_3d(&mut self, _m: &Module, _host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let Some(pos) = self.render_pos.filter(|_| self.render.get()) else { return };
        let mut r = Renderer3D::default();
        r.block(pos, self.side.get(), self.line.get(), self.shape_mode.get(), 0);
        r.flush(&mut *event.draw);
    }

    fn info_string(&self) -> Option<String> {
        self.name.clone()
    }
}
