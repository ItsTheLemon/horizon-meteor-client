// AvatarRendererMixin.updateRenderState$scale: the state's scale is the shadow's, too.
fn chams_shadow(
    game: &mut Game<'_>,
    alpha: f64,
    operation: impl FnOnce(&mut Game<'_>, f64) -> Vec<(glam::DVec3, f32, f32)>,
) -> Vec<(glam::DVec3, f32, f32)> {
    let scaled = crate::game::remote::meteor_chams::scale(game);
    let casters = operation(game, alpha);
    crate::game::remote::meteor_chams::unscale(game, scaled);
    casters
}
