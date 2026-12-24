//! `systems.modules.movement.Jesus`.
use crate::pathing::{self, Assume};
use crate::keys;
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{Me, Out, PlayerMove, cells, is_air, me, moved};
use crate::settings::{Setting, Settings, boolean, int};
use mod_api::ClientHost;
use super::speed;

crate::meteor_enum!(
    pub enum Mode { Solid => "Solid", Ignore => "Ignore" }
);

#[derive(Clone)]
struct Set {
    powder_snow: Setting<bool>,
    ncp_bypass: Setting<bool>,
    slow_down: Setting<bool>,
    water_mode: Setting<Mode>,
    dip_if_burning: Setting<bool>,
    dip_on_sneak_water: Setting<bool>,
    dip_on_fall_water: Setting<bool>,
    dip_fall_height_water: Setting<i32>,
    lava_mode: Setting<Mode>,
    dip_if_fire_resistant: Setting<bool>,
    dip_on_sneak_lava: Setting<bool>,
    dip_on_fall_lava: Setting<bool>,
    dip_fall_height_lava: Setting<i32>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.group("General");
        let sg_water = settings.group("Water");
        let sg_lava = settings.group("Lava");
        let powder_snow = sg_general.add(boolean("powder-snow", "Walk on powder snow.", true));
        let ncp_bypass = sg_general.add(boolean("ncp-bypass", "Whether to apply a bypass for NCP.", false));
        let slow_down = sg_general.add(boolean("slow-down", "Further movement option to try bypassing NCP", false).visible({ let ncp_bypass = ncp_bypass.clone(); move || ncp_bypass.get() }));
        let water_mode = sg_water.add(Mode::setting("mode", "How to treat the water.", Mode::Solid));
        let dip_if_burning = sg_water.add(boolean("dip-if-burning", "Lets you go into the water when you are burning.", true).visible({ let water_mode = water_mode.clone(); move || water_mode.get() == Mode::Solid }));
        let dip_on_sneak_water = sg_water.add(boolean("dip-on-sneak", "Lets you go into the water when your sneak key is held.", true).visible({ let water_mode = water_mode.clone(); move || water_mode.get() == Mode::Solid }));
        let dip_on_fall_water = sg_water.add(boolean("dip-on-fall", "Lets you go into the water when you fall over a certain height.", true).visible({ let water_mode = water_mode.clone(); move || water_mode.get() == Mode::Solid }));
        let dip_fall_height_water = sg_water.add(int("dip-fall-height", "The fall height at which you will go into the water.", 4).range(1, 255).slider(3, 20).visible({ let water_mode = water_mode.clone(); let dip_on_fall_water = dip_on_fall_water.clone(); move || water_mode.get() == Mode::Solid && dip_on_fall_water.get() }));
        let lava_mode = sg_lava.add(Mode::setting("mode", "How to treat the lava.", Mode::Solid));
        let dip_if_fire_resistant = sg_lava.add(boolean("dip-if-resistant", "Lets you go into the lava if you have Fire Resistance effect.", true).visible({ let lava_mode = lava_mode.clone(); move || lava_mode.get() == Mode::Solid }));
        let dip_on_sneak_lava = sg_lava.add(boolean("dip-on-sneak", "Lets you go into the lava when your sneak key is held.", true).visible({ let lava_mode = lava_mode.clone(); move || lava_mode.get() == Mode::Solid }));
        let dip_on_fall_lava = sg_lava.add(boolean("dip-on-fall", "Lets you go into the lava when you fall over a certain height.", true).visible({ let lava_mode = lava_mode.clone(); move || lava_mode.get() == Mode::Solid }));
        let dip_fall_height_lava = sg_lava.add(int("dip-fall-height", "The fall height at which you will go into the lava.", 4).range(1, 255).slider(3, 20).visible({ let lava_mode = lava_mode.clone(); let dip_on_fall_lava = dip_on_fall_lava.clone(); move || lava_mode.get() == Mode::Solid && dip_on_fall_lava.get() }));
        Set { powder_snow, ncp_bypass, slow_down, water_mode, dip_if_burning, dip_on_sneak_water, dip_on_fall_water, dip_fall_height_water, lava_mode, dip_if_fire_resistant, dip_on_sneak_lava, dip_on_fall_lava, dip_fall_height_lava }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "jesus", "Walk on liquids and powder snow like Jesus."), Jesus::new);
}

super::shared!("jesus");

// ---- behaviour
struct Jesus {
    s: Set,
    ascending: i32,
    swimming_ticks: i32,
    /// `prePathManagerWalkOnWater` / `WalkOnLava`.
    pre_path_manager: [bool; 2],
}

thread_local! {
    static BUBBLES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `isInBubbleColumn = true`, from EntityMixin.
pub fn in_bubble_column() {
    if super::is_on("jesus") {
        BUBBLES.set(true);
    }
}

/// `canWalkOnPowderSnow()`.
pub fn can_walk_on_powder_snow() -> bool {
    on().is_some_and(|s| s.powder_snow.get())
}

impl Jesus {
    fn new(settings: &Settings) -> Self {
        let s = Set::new(settings);
        share(&s);
        Jesus { s, ascending: 0, swimming_ticks: 0, pre_path_manager: [false; 2] }
    }
    fn water_solid(&self, me: Me) -> bool {
        let p = me.body();
        if p.spectator || p.flying || me.vehicle().is_some_and(|v| v.boat) || super::is_on("flight") {
            return false;
        }
        if self.s.dip_if_burning.get() && p.on_fire
            || self.s.dip_on_sneak_water.get() && keys::is_down(keys::SHIFT)
            || self.s.dip_on_fall_water.get() && p.fall_distance > f64::from(self.s.dip_fall_height_water.get())
        {
            return false;
        }
        self.s.water_mode.get() == Mode::Solid
    }
    fn lava_solid(&self, me: Me) -> bool {
        let p = me.body();
        if p.spectator || p.flying || me.vehicle().is_some_and(|v| v.strider) {
            return false;
        }
        let solid = self.s.lava_mode.get() == Mode::Solid;
        if self.lava_dangerous(me) && solid {
            return true;
        }
        if self.s.dip_on_sneak_lava.get() && keys::is_down(keys::SHIFT)
            || self.s.dip_on_fall_lava.get() && p.fall_distance > f64::from(self.s.dip_fall_height_lava.get())
        {
            return false;
        }
        solid
    }
    fn lava_dangerous(&self, me: Me) -> bool {
        if !self.s.dip_if_fire_resistant.get() {
            return true;
        }
        me.effect("minecraft:fire_resistance")
            .is_none_or(|(_, duration)| f64::from(duration) <= 15.0 * 20.0 * me.attribute("minecraft:burning_time"))
    }
    /// Water and lava under the player, with nothing solid beside them.
    fn over_liquid(&self, me: Me) -> [bool; 2] {
        let mut b = me.body().bounds();
        if let Some(v) = me.vehicle() {
            for i in 0..3 {
                b[i] = b[i].min(v.bounds[i]);
                b[i + 3] = b[i + 3].max(v.bounds[i + 3]);
            }
        }
        let (mut water, mut lava) = (false, false);
        for at in cells(moved(b, [0.0, -0.01, 0.0])) {
            let block = me.block(at);
            if block == "minecraft:water" || me.fluid(at).is_some_and(|f| f.water && f.source) {
                water = true;
            } else if block == "minecraft:lava" {
                lava = true;
            } else if !block.is_empty() && !is_air(&block) {
                return [false; 2];
            }
        }
        [water, lava]
    }
}

impl Behaviour for Jesus {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.pre_path_manager = [Assume::WalkOnWater, Assume::WalkOnLava].map(pathing::settings::get);
        pathing::settings::set(Assume::WalkOnWater, self.s.water_mode.get() == Mode::Solid);
        pathing::settings::set(Assume::WalkOnLava, self.s.lava_mode.get() == Mode::Solid);
    }
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        pathing::settings::set(Assume::WalkOnWater, self.pre_path_manager[0]);
        pathing::settings::set(Assume::WalkOnLava, self.pre_path_manager[1]);
    }
    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let Some(me) = me() else { return };
        let bubbles = BUBBLES.replace(false);
        let p = me.body();
        if p.visually_swimming || p.in_water && !self.water_solid(me) || p.in_lava && !self.lava_solid(me) {
            return;
        }
        let vehicle = me.vehicle();
        let (velocity, in_fluid, pos) = match vehicle {
            Some(v) => (v.velocity, v.in_water || v.in_lava, v.pos),
            None => (p.velocity, p.in_water || p.in_lava, p.pos),
        };
        let set_y = |y: f64| match vehicle {
            Some(_) => me.set_vehicle_velocity([velocity[0], y, velocity[2]]),
            None => me.set_velocity_y(y),
        };
        if bubbles {
            if keys::is_down(keys::JUMP) && velocity[1] < 0.11 {
                set_y(0.11);
            }
            return;
        }
        if in_fluid {
            set_y(0.11);
            self.ascending = 0;
            return;
        }
        let [x, y, z] = pos.map(|c| c.floor() as i32);
        let below = [x, y - 1, z];
        let block = me.block(below);
        if self.ascending == 0 {
            set_y(0.11);
        } else if self.ascending == 1
            && (matches!(block.as_str(), "minecraft:water" | "minecraft:lava") || me.property(below, "waterlogged").as_deref() == Some("true"))
        {
            set_y(0.0);
        }
        self.ascending = self.ascending.wrapping_add(1);
    }
    fn walk_on_fluid(&mut self, _: &Module, me: Me, fluid: &str, walk: &mut bool) {
        if me.body().swimming {
            return;
        }
        *walk |= match fluid.trim_start_matches("minecraft:").trim_start_matches("flowing_") {
            "water" => self.water_solid(me),
            "lava" => self.lava_solid(me),
            _ => false,
        };
    }
    fn solid_shapes(&mut self, _: &Module, me: Me, min: [f64; 3], max: [f64; 3], out: &mut Vec<[f64; 6]>) {
        let p = me.body();
        let water = !p.in_water && self.water_solid(me);
        let lava = !p.in_lava && self.lava_solid(me);
        if !water && !lava {
            return;
        }
        let dangerous = self.lava_dangerous(me);
        for at in cells([min[0], min[1], min[2], max[0], max[1], max[2]]) {
            let Some(fluid) = me.fluid(at) else { continue };
            let under = f64::from(at[1]) <= p.pos[1] - 1.0;
            let block = me.block(at);
            if water && under && fluid.water && (block == "minecraft:water" || fluid.source)
                || lava && block == "minecraft:lava" && (dangerous || under)
            {
                let [x, y, z] = at.map(f64::from);
                out.push([x, y, z, x + 1.0, y + 1.0, z + 1.0]);
            }
        }
    }
    fn packet_sending(&mut self, _: &Module, me: Me, packet: &mut Out) -> bool {
        let Out::Move(mv) = packet else { return true };
        let p = me.body();
        if !self.s.ncp_bypass.get() || p.in_water || p.in_lava || p.fall_distance > 3.0 {
            return true;
        }
        let [water, lava] = self.over_liquid(me);
        if !(water && self.water_solid(me) || lava && self.lava_solid(me)) {
            return true;
        }
        mv.on_ground = false;
        if let Some(pos) = mv.pos.as_mut().filter(|_| p.on_ground) {
            pos[1] -= 0.02 + 0.0001 * f64::from(self.swimming_ticks);
        }
        true
    }
    fn player_move(&mut self, _: &Module, me: Me, e: &mut PlayerMove) {
        if !self.s.ncp_bypass.get() {
            return;
        }
        let [water, lava] = self.over_liquid(me);
        if !(water && self.water_solid(me) || lava && self.lava_solid(me)) {
            self.swimming_ticks = 0;
            return;
        }
        self.swimming_ticks += 1;
        if self.swimming_ticks < 15 {
            let p = me.body();
            if p.on_ground {
                let [x, z] = speed::transform_strafe(&p, if p.is_moving() { 0.2873 } else { 0.0 });
                e.set_xz(me, x, z);
            }
            return;
        }
        self.swimming_ticks = 0;
        if self.s.slow_down.get() {
            e.set_xz(me, 0.0, 0.0);
        }
        me.set_velocity_y(0.08);
        e.follow(me);
    }
}
