// AttackRangeMixin.modifyHitboxMargin (Hitboxes): the attacker is the local player.
fn hitbox_margin(reach: (f32, f32, f32)) -> (f32, f32, f32) {
    (reach.0, reach.1, reach.2 + mod_meteor_client::modules::combat::hitboxes::own_value() as f32)
}
