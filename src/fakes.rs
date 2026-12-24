//! `utils.entity.fakeplayer.FakePlayerEntity`: a second player only this client has, standing where
//! `mc.player` is. Horizon refuses a player without a list entry, so the game's side adds one for the
//! moment it is made.
use crate::motion;
use mod_api::ClientHost;
use std::cell::RefCell;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fake {
    pub id: u32,
    /// Its push does not move the player.
    pub do_not_push: bool,
    /// Not drawn while the camera is in it.
    pub hide_when_inside_camera: bool,
    /// The crosshair goes through it, and nothing targets it.
    pub no_hit: bool,
}

thread_local! {
    static FAKES: RefCell<Vec<Fake>> = const { RefCell::new(Vec::new()) };
}

/// `new FakePlayerEntity(mc.player, name, health, copyInv)`, then `spawn()`. Health over 20 is absorption
/// besides. `like` holds the flags.
pub fn spawn(name: &str, health: f32, copy_inv: bool, like: Fake) -> Option<u32> {
    let me = motion::me()?;
    let id = me.spawn_fake(name, health, copy_inv)?;
    FAKES.with_borrow_mut(|f| f.push(Fake { id, ..like }));
    Some(id)
}

/// `despawn()`.
pub fn despawn(id: u32) {
    FAKES.with_borrow_mut(|f| f.retain(|f| f.id != id));
    if let Some(me) = motion::me() {
        me.remove_entity(id);
    }
}

/// Every one in the level.
pub fn ids() -> Vec<u32> {
    FAKES.with_borrow(|f| f.iter().map(|f| f.id).collect())
}

/// The level is gone, and they with it.
pub fn clear() {
    FAKES.with_borrow_mut(Vec::clear);
}

/// `entity instanceof FakePlayerEntity`.
pub fn get(id: u32) -> Option<Fake> {
    FAKES.with_borrow(|f| f.iter().find(|f| f.id == id).copied())
}

/// EntityRenderDispatcherMixin: whether the camera's block is one of the two it stands in.
pub fn hidden(host: &dyn ClientHost, id: u32) -> bool {
    if !get(id).is_some_and(|f| f.hide_when_inside_camera) {
        return false;
    }
    let (Some(camera), Some(at)) = (host.camera(), host.entity(id).and_then(|e| e.position(host))) else { return false };
    let [cx, cy, cz] = camera.position.map(|c| c.floor() as i32);
    let [x, y, z] = at.map(|c| c.floor() as i32);
    cx == x && cz == z && (cy == y || cy == y + 1)
}
