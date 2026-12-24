// PlayerInfoMixin.onGetTexture (NameProtect): the own textures out of sight while the skins are resolved.
fn meteor_skins_start(game: &mut Game<'_>) {
    crate::game::remote::meteor_player::skins_start(game);
}
