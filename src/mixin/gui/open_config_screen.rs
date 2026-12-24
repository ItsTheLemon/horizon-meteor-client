// `ModMenuIntegration`: the Config button of this mod's entry in Options > Mods opens the
// Modules screen instead of Horizon's page of settings rows.
fn meteor_open_config_screen(game: &mut Game<'_>, i: usize) -> ::core::ops::ControlFlow<()> {
    let id = mod_meteor_client::ID;
    if game.settings.mods.installed.get(i).is_none_or(|m| m.id != id) {
        return ::core::ops::ControlFlow::Continue(());
    }
    game.native_mod_screen = Some(id.to_owned());
    game.native_replaced_screen = None;
    game.set_screen(Screen::Mod);
    if game.screen != Screen::Mod {
        game.native_mod_screen = None;
    } else {
        mod_meteor_client::gui::opened_from_mods_page();
    }
    ::core::ops::ControlFlow::Break(())
}
