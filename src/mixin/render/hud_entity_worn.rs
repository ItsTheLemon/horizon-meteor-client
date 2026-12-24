// HudRenderer.entity draws the whole renderer: Horizon's DrawContext::entity leaves out what a player wears and holds.
fn hud_entity_worn(
    game: &Game<'_>,
    mob: &Mob,
    out: &mut Vec<Vertex>,
    operation: impl FnOnce(&Game<'_>, &Mob, &mut Vec<Vertex>) -> (),
) -> () {
    operation(game, mob, out);
    if mod_meteor_client::hud::is_upright() {
        crate::game::remote::meteor_player::worn(game, mob, out);
    }
}
