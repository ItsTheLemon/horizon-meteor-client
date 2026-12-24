// MobEffectInstanceMixin.tick (PotionSaver): a saved effect does not count down; its blend still ticks.
fn meteor_potion_saver(
    effects: &mut horizon_client::effects::PlayerEffects,
    darkness: &mut (f32, f32),
) -> ::core::ops::ControlFlow<()> {
    use mod_meteor_client::modules::player::potion_saver;
    if !potion_saver::freezing_now() {
        return ::core::ops::ControlFlow::Continue(());
    }
    for e in &mut effects.list {
        if e.duration != 0 && potion_saver::preserves(e.id) {
            e.client_blend = (e.client_blend.1, !e.ends_within(0));
        } else {
            e.tick_client();
        }
    }
    *darkness = super::sculk::darkness_blend_tick(effects, *darkness);
    ::core::ops::ControlFlow::Break(())
}
