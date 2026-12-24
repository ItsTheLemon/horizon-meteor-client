// HudRenderer.entity: no tilt of the whole model.
fn hud_entity(turn: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    if mod_meteor_client::hud::is_upright() { (turn.0, turn.1, turn.2, 0.0) } else { turn }
}
