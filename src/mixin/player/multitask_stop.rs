// MinecraftMixin.handleKeybindsInjectStopUsingItem (Multitask).
fn meteor_multitask_stop(value: (), world: &mut RemoteInputWorld<'_, '_>) {
    mod_meteor_client::modules::player::multitask::before_first_check();
    if mod_meteor_client::modules::player::multitask::attacking_entities() && world.0.using.is_some() && !world.0.right {
        horizon_client::interaction_input::InteractionWorld::release_using(world);
    }
    value
}
