// MultiPlayerGameModeMixin: `AttackEntityEvent`, and `PacketEvent.Send` of the attack's packet.
fn attacking(game: &mut Game<'_>, id: i32) -> ::core::ops::ControlFlow<bool> {
    if crate::game::remote::meteor_game::attacking(game, id) {
        ::core::ops::ControlFlow::Break(false)
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
