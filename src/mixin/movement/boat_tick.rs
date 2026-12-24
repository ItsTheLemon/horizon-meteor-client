// AbstractBoatMixin and EntityMoveEvent for the boat the player rows.
fn boat_tick(game: &mut Game<'_>, b: &mut Boat, controlled: bool) -> ::core::ops::ControlFlow<Boat> {
    crate::game::remote::meteor_motion::on_boat(game, b, controlled)
}
