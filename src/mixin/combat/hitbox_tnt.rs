// EntityMixin.onGetPickRadius (Hitboxes): primed TNT.
fn hitbox_tnt(game: &dyn crate::game::remote::meteor_game::Picks, reach: f64) -> ::core::ops::ControlFlow<Option<(&PrimedTnt, f64)>> {
    if !mod_meteor_client::modules::combat::hitboxes::active() {
        return ::core::ops::ControlFlow::Continue(());
    }
    ::core::ops::ControlFlow::Break(game.tnt(reach))
}
