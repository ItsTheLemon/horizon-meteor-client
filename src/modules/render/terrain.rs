//! What Xray and Wall Hack ask of the chunk mesher. `native/terrain.rs` reads it every frame.
use mod_api::{BlockPart, BlockState, ClientHost, SectionGeometry, SectionGeometryContext};
use std::cell::Cell;
use std::collections::HashSet;
use std::sync::{LazyLock, OnceLock, RwLock};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

thread_local! {
    static CHANGES: Cell<u32> = const { Cell::new(0) };
}

/// `levelExtractor.allChanged()` of a setting; without effect while its module is off.
pub fn changed() {
    CHANGES.set(CHANGES.get().wrapping_add(1));
}

pub fn changes() -> u32 {
    CHANGES.get()
}

/// `IrisApi.isShaderPackInUse()`.
pub static SHADER_PACK: AtomicBool = AtomicBool::new(false);

/// `getWidget` of Xray and Wall Hack.
pub fn shader_warning() -> Option<crate::gui::widget::VList> {
    SHADER_PACK.load(Relaxed).then(|| {
        let mut list = crate::gui::widget::VList::default();
        crate::gui::widget::Container::add(
            &mut list,
            crate::gui::controls::label("Warning: Due to shaders in use, opacity is overridden to 0."),
        );
        list
    })
}

/// The states the mesher takes for air.
pub static HIDDEN: LazyLock<RwLock<HashSet<BlockState>>> = LazyLock::new(RwLock::default);

/// The part every vanilla block gets, so the mesher asks about it.
pub struct Visibility;

#[mod_api::horizon_part]
impl BlockPart for Visibility {
    fn block_render_visibility(&self, _: &dyn ClientHost, event: &mut mod_api::BlockRenderVisibilityEvent) {
        event.hidden |= HIDDEN.read().is_ok_and(|h| h.contains(&event.state));
    }
}

/// Attaches `Visibility` to the vanilla blocks (their ids, from the 26.3 blockstate files).
pub fn register_parts(r: &mut dyn mod_api::Registrar) {
    for name in super::vanilla_blocks::BLOCKS.split_whitespace() {
        let block = r.block_key(&format!("minecraft:{name}"));
        r.block_part(block, Visibility);
    }
}

/// Fills in the faces Xray shows where the mesher leaves them out.
pub static FACES: OnceLock<fn([i32; 3], &mut dyn SectionGeometryContext)> = OnceLock::new();

pub struct Faces;

impl SectionGeometry for Faces {
    fn add(&self, origin: [i32; 3], context: &mut dyn SectionGeometryContext) {
        if let Some(add) = FACES.get() {
            add(origin, context);
        }
    }
}
