// `skip-swapping-animation`: the held stack is shown at once. The main hand's answer is noted
// for `old-animations`.
fn hand_same(value: bool, held: &(usize, Option<ItemStack>)) -> bool {
    let same = value || mod_meteor_client::modules::render::hand_view::config().is_some_and(|c| c.skip_swapping);
    if held.0 != OFFHAND {
        mod_meteor_client::modules::render::hand_view::note_main(same);
    }
    same
}
