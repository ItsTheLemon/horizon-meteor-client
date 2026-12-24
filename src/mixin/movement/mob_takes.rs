// MobMixin.isSaddled for the mob that is used.
fn mob_takes(game: &mut Game<'_>, i: usize, hand: Hand) -> ::core::ops::ControlFlow<bool> {
    crate::game::remote::meteor_motion::on_mob_takes(game, i, hand, true)
}
