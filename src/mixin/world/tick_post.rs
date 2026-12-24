fn meteor_tick_post(game: &mut Game<'_>) {
    crate::game::remote::meteor_native::arm(game);
    crate::game::remote::meteor_misc::arm(game);
    crate::game::remote::meteor_player::arm(game);
    // HandView's `old-animations`: the main hand's height heads to 1 whatever the attack strength.
    // Set here, after the hand's own tick, when that tick kept the held stack shown.
    let Some(c) = mod_meteor_client::modules::render::hand_view::config() else { return };
    if !c.old_animations || game.hands_busy() {
        return;
    }
    let held = game.inventory[game.selected].as_ref();
    let same = mod_meteor_client::modules::render::hand_view::main_same()
        || held.is_some_and(|s| !game.pack.item_renderer.models.hand_animation_on_swap(&horizon_client::item_render::stack_view(s)));
    if same && !(c.sword_slash && held.is_some_and(|s| s.item.ends_with("_sword"))) {
        game.heights.main = game.heights.old_main + (1.0 - game.heights.old_main).clamp(-0.4, 0.4);
    }
}
