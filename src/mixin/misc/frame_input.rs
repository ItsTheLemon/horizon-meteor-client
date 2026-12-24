// `MinecraftRenderFrameMixin`: the keys act after every frame.
fn meteor_frame_input(game: &mut Game<'_>) {
    crate::game::remote::meteor_misc::frame_input(game);
}
