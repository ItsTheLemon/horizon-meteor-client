// AutoFish: `mc.player.fishing`'s `getHookedIn()` and `currentState`.
fn meteor_hook_state(value: (), game: &Game<'_>) {
    if let Some(hook) = game.hook.as_ref() {
        mod_meteor_client::modules::player::auto_fish::hook_state(
            hook.hooked_in().is_some(),
            hook.state == State::Bobbing,
        );
    }
    value
}
