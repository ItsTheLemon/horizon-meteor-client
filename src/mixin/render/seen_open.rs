// `isInvisibleTo` in the renderer: NoRender invisibility and ESP's entities are drawn as a spectator sees
// them. Between a mob's outline and its `invisible_mob_pass` the game asks only `invisible_to`, with
// `Game::spectator`: that answers yes for such a mob (`seen_spectator.rs`) until `seen_close.rs`.
fn seen_open(value: Option<u32>, mob: &horizon_client::mobs::Mob) -> Option<u32> {
    use mod_meteor_client::modules::render::{esp, no_render};
    esp::SEEN.set(mob.is_invisible() && (no_render::on(|v| &v.invisibility) || esp::shows_invisible(mob.id)));
    value
}
