// `updateRenderState$scale`: a larger player's name tag goes up with it.
fn chams_tag(mut value: glam::DVec3, mob: &horizon_client::mobs::Mob) -> glam::DVec3 {
    if &*mob.kind.id == "minecraft:player"
        && let Some(scale) = mod_meteor_client::modules::render::chams::player_scale(false)
    {
        let height = mob.dims().1;
        value.y += height * f64::from(scale) - height;
    }
    value
}
