// Asked for each mob right before its name's `invisible_to`; see `no_invisibility.rs`.
fn named_mob(mob: &horizon_client::mobs::Mob) {
    use mod_meteor_client::modules::render::{esp, no_render};
    esp::NAMED.set(no_render::on(|v| &v.invisibility) || esp::shows_invisible(mob.id));
}
