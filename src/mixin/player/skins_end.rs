// The textures back again; and a fake player wears the own skin (`FakePlayerEntity.getPlayerInfo`).
fn meteor_skins_end(value: (), game: &mut Game<'_>) {
    crate::game::remote::meteor_player::skins_end(game);
    value
}
