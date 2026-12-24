//! `systems.modules.world.LiquidFiller`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, double, int, list};
use crate::{interact, inv, place, utils};
use mod_api::{ClientHost, HostBlockStates};

crate::meteor_enum!(
    enum PlaceIn { Both => "Both", Water => "Water", Lava => "Lava" }
);
crate::meteor_enum!(
    enum SortMode { None => "None", Closest => "Closest", Furthest => "Furthest", TopDown => "TopDown", BottomUp => "BottomUp" }
);
crate::meteor_enum!(
    enum Shape { Sphere => "Sphere", UniformCube => "UniformCube" }
);
crate::meteor_enum!(
    enum ListMode { Whitelist => "Whitelist", Blacklist => "Blacklist" }
);

const FILL: &[&str] = &[
    "minecraft:dirt", "minecraft:cobblestone", "minecraft:stone", "minecraft:netherrack", "minecraft:diorite",
    "minecraft:granite", "minecraft:andesite",
];

struct LiquidFiller {
    place_in: Setting<PlaceIn>,
    shape: Setting<Shape>,
    range: Setting<f64>,
    walls_range: Setting<f64>,
    delay: Setting<i32>,
    max_blocks: Setting<i32>,
    sort: Setting<SortMode>,
    rotate: Setting<bool>,
    list_mode: Setting<ListMode>,
    whitelist: Setting<Vec<String>>,
    blacklist: Setting<Vec<String>>,
    timer: i32,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::World, "liquid-filler", "Places blocks inside of liquid source blocks within range of you."),
        LiquidFiller::new,
    );
}

impl LiquidFiller {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let w = settings.group("Whitelist");
        let place_in = g.add(PlaceIn::setting("place-in", "What type of liquids to place in.", PlaceIn::Both));
        let shape = g.add(Shape::setting("shape", "The shape of placing algorithm.", Shape::Sphere));
        let range = g.add(double("place-range", "The range at which blocks can be placed.", 4.5).min(0).slider_max(6));
        let walls_range =
            g.add(double("walls-range", "Range in which to place when behind blocks.", 4.5).min(0).slider_max(6));
        let delay = g.add(int("delay", "Delay between actions in ticks.", 0).min(0));
        let max_blocks = g.add(
            int("max-blocks-per-tick", "Maximum blocks to try to place per tick.", 1).min(1).slider(1, 10),
        );
        let sort = g.add(SortMode::setting("sort-mode", "The blocks you want to place first.", SortMode::Furthest));
        let rotate = g.add(boolean("rotate", "Automatically rotates towards the space targeted for filling.", true));
        let list_mode = w.add(ListMode::setting("list-mode", "Selection mode.", ListMode::Whitelist));
        let l = list_mode.clone();
        let whitelist = w.add(
            list(ListOf::Block, "whitelist", "The allowed blocks that it will use to fill up the liquid.", FILL)
                .visible(move || l.get() == ListMode::Whitelist),
        );
        let l = list_mode.clone();
        let blacklist = w.add(
            list(ListOf::Block, "blacklist", "The denied blocks that it not will use to fill up the liquid.", &[])
                .visible(move || l.get() == ListMode::Blacklist),
        );
        LiquidFiller {
            place_in, shape, range, walls_range, delay, max_blocks, sort, rotate, list_mode, whitelist, blacklist,
            timer: 0,
        }
    }

    fn within(&self, host: &dyn ClientHost, at: [i32; 3], range: f64) -> bool {
        let Some(me) = utils::player_entity(host) else { return false };
        let Some(p) = me.position(host) else { return false };
        match self.shape.get() {
            Shape::UniformCube => {
                let block = p.map(|c| c.floor() as i32);
                (0..3).map(|i| (at[i] - block[i]).abs()).max().is_some_and(|d| f64::from(d) <= range.floor())
            }
            Shape::Sphere => utils::squared_distance(p, at.map(|c| f64::from(c) + 0.5)) <= range * range,
        }
    }

    fn out_of_range(&self, host: &dyn ClientHost, at: [i32; 3]) -> bool {
        if !self.within(host, at, self.range.get()) {
            return true;
        }
        interact::behind_blocks(host, at) && !self.within(host, at, self.walls_range.get())
    }
}

impl Behaviour for LiquidFiller {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.timer = 0;
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        if self.timer < self.delay.get() {
            self.timer += 1;
            return;
        }
        self.timer = 0;
        let whitelist = self.list_mode.get() == ListMode::Whitelist;
        let listed = if whitelist { self.whitelist.get() } else { self.blacklist.get() };
        let found = inv::find_in_hotbar(host, &|s| {
            s.and_then(|s| place::block_of(host, s)).is_some_and(|id| listed.contains(&id) == whitelist)
        });
        if !found.found() {
            return;
        }
        let Some(p) = utils::player_entity(host).and_then(|me| me.position(host)) else { return };
        let range = self.range.get();
        let place_in = self.place_in.get();
        let mut blocks = Vec::new();
        utils::block_iterator(host, (range + 1.0).ceil() as i32, range.ceil() as i32, |pos, state| {
            // a source of the liquid asked for
            let Some(fluid) = host.state_fluid_state(state).filter(|f| f.source) else { return };
            let id = fluid.fluid.id(host);
            let is_water = id == "minecraft:water";
            let is_lava = id == "minecraft:lava";
            let wanted = match place_in {
                PlaceIn::Both => is_water || is_lava,
                PlaceIn::Water => is_water,
                PlaceIn::Lava => is_lava,
            };
            // the range test is cheap: before the world is asked about the block again
            if wanted && !self.out_of_range(host, pos) && place::can_place(host, pos, true) {
                blocks.push(pos);
            }
        });
        let sort = self.sort.get();
        match sort {
            SortMode::TopDown => blocks.sort_by_key(|b| -b[1]),
            SortMode::BottomUp => blocks.sort_by_key(|b| b[1]),
            SortMode::None => {}
            _ => {
                let sign = if sort == SortMode::Closest { 1.0 } else { -1.0 };
                let distance = |b: &[i32; 3]| utils::squared_distance(p, b.map(|c| f64::from(c) + 0.5)) * sign;
                blocks.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
            }
        }
        for pos in blocks.into_iter().take(self.max_blocks.get().max(0) as usize) {
            place::place_at(host, pos, found, self.rotate.get().then_some(0), true, true, true);
        }
    }
}
