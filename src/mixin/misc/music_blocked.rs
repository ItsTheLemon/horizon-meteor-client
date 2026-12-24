// `MusicManagerMixin`: SoundBlocker ends the music it blocks.
fn meteor_music_blocked(game: &mut Game<'_>) {
    let current = game.music.current(&game.audio.engine);
    if current.is_some_and(mod_meteor_client::modules::misc::sound_blocker::should_block) {
        let (music, _) = game.situational_music();
        game.music.stop_playing(music.as_ref(), &mut game.audio);
    }
}
