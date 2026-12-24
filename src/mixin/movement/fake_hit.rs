// The crosshair goes through a fake player with `noHit`.
fn fake_hit(value: Option<(usize, f64, [f64; 3])>, game: &Game<'_>) -> Option<(usize, f64, [f64; 3])> {
    crate::game::remote::meteor_motion::on_mob_hit(game, value)
}
