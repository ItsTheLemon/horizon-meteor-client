// EntityMixin.onGetPickRadius (Hitboxes): falling blocks.
fn hitbox_falling(game: &dyn crate::game::remote::meteor_game::Picks, reach: f64) -> ::core::ops::ControlFlow<Option<(&super::FallingBlock, f64)>> {
    if !mod_meteor_client::modules::combat::hitboxes::active() {
        return ::core::ops::ControlFlow::Continue(());
    }
    ::core::ops::ControlFlow::Break(game.falling(reach))
}
