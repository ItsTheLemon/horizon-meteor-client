//! combat modules: one file per module, registered here in the order of `Modules.initCombat()`.
pub mod auto_armor;
pub mod auto_exp;
pub mod auto_log;
pub mod auto_totem;
pub mod auto_weapon;
pub mod anchor_aura;
pub mod anti_anvil;
pub mod anti_bed;
pub mod arrow_dodge;
pub mod attribute_swap;
pub mod auto_anvil;
pub mod auto_city;
pub mod auto_trap;
pub mod auto_web;
pub mod bed_aura;
pub mod bow_aimbot;
pub mod bow_spam;
pub mod burrow;
pub mod criticals;
pub mod crystal_aura;
pub mod hitboxes;
pub mod hole_filler;
pub mod kill_aura;
pub mod offhand;
pub mod quiver;
pub mod self_anvil;
pub mod self_trap;
pub mod self_web;
pub mod surround;

thread_local! {
    /// `CrystalAura.kaTimer`; 0 while it is off.
    static KA_TIMER: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

/// `isActive(CrystalAura) && kaTimer > 0`: Kill Aura waits for it.
pub fn crystal_aura_places() -> bool {
    KA_TIMER.get() > 0
}

use crate::renderer::{Color, Renderer3D, ShapeMode};
use crate::settings::Setting;
use crate::{inv, player};
use mod_api::ClientHost;

/// `InvUtils.findInHotbar(stack -> blocks.contains(Block.byItem(stack.getItem())))`.
fn find_block(host: &dyn ClientHost, blocks: &Setting<Vec<String>>) -> inv::Found {
    inv::find_in_hotbar(host, &|s| {
        s.and_then(|s| crate::place::block_of(host, s)).is_some_and(|b| blocks.with(|v| v.contains(&b)))
    })
}

/// `mc.player.getAbilities().instabuild`, or an arrow to shoot.
fn has_arrows(host: &dyn ClientHost) -> bool {
    crate::interact::is_creative(host)
        || inv::find_item(host, &["minecraft:arrow", "minecraft:spectral_arrow", "minecraft:tipped_arrow"]).found()
}

/// `Block.byItem(stack.getItem()) instanceof AnvilBlock`.
fn is_anvil(host: &dyn ClientHost, stack: Option<&mod_api::ItemStack>) -> bool {
    let block = stack.and_then(|s| crate::place::block_of(host, s));
    matches!(block.as_deref(), Some("minecraft:anvil" | "minecraft:chipped_anvil" | "minecraft:damaged_anvil"))
}

/// The `isOutOfRange(blockPos)` that the placing modules share: `at` is the point of the block they look at.
fn out_of_range(host: &dyn ClientHost, pos: [i32; 3], at: [f64; 3], range: f64, walls: f64) -> bool {
    use mod_api::{ClipBlock, ClipFluid};
    if !player::within_point(host, at, range) {
        return true;
    }
    let level = host.client_session().client_level();
    let hit = level.and_then(|l| l.clip(host, player::eye(host), at, ClipBlock::Collider, ClipFluid::None));
    // a miss names the block of its end, which is `pos`
    hit.is_some_and(|h| !h.miss && h.block != pos) && !player::within_point(host, at, walls)
}

/// The render settings of Auto Trap and Hole Filler: the coming placements in one colour, the next in another.
struct NextRender {
    render: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    side: Setting<Color>,
    line: Setting<Color>,
    next_side: Setting<Color>,
    next_line: Setting<Color>,
}

impl NextRender {
    fn draw(&self, blocks: impl Iterator<Item = ([i32; 3], i32)>, next: i32, draw: &mut dyn mod_api::WorldDrawContext) {
        if !self.render.get() {
            return;
        }
        let mut r = Renderer3D::default();
        for (i, (pos, exclude)) in blocks.enumerate() {
            let (side, line) =
                if (i as i32) < next { (&self.next_side, &self.next_line) } else { (&self.side, &self.line) };
            r.block(pos, side.get(), line.get(), self.shape_mode.get(), exclude);
        }
        r.flush(draw);
    }
}

pub fn register() {
    anchor_aura::register();
    anti_anvil::register();
    anti_bed::register();
    arrow_dodge::register();
    attribute_swap::register();
    auto_anvil::register();
    auto_armor::register();
    auto_city::register();
    auto_exp::register();
    auto_log::register();
    auto_totem::register();
    auto_trap::register();
    auto_weapon::register();
    auto_web::register();
    bed_aura::register();
    bow_aimbot::register();
    bow_spam::register();
    burrow::register();
    criticals::register();
    crystal_aura::register();
    hitboxes::register();
    hole_filler::register();
    kill_aura::register();
    offhand::register();
    quiver::register();
    self_anvil::register();
    self_trap::register();
    self_web::register();
    surround::register();
}
