// The client API reads only the local player as a living entity. The name tag pass places a tag
// for every drawn mob and other player within its tag distance (64 blocks unless a server changes
// it), so their data is copied from there.
fn mob_tags(mob: &horizon_client::mobs::Mob) {
    mod_meteor_client::mobs::put(mob.id, crate::game::remote::meteor_game::copy_mob(mob));
}
