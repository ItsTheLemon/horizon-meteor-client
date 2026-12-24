// `shouldShowName` asks `isInvisibleTo` too: NoRender invisibility and ESP's entities keep their name.
// The mob is the one `named_mob.rs` saw last.
fn no_invisibility(
    own: Option<&horizon_client::scoreboard::Team>,
    viewer: Option<&horizon_client::scoreboard::Team>,
    spectator: bool,
    invisible: bool,
    operation: impl FnOnce(Option<&horizon_client::scoreboard::Team>, Option<&horizon_client::scoreboard::Team>, bool, bool) -> bool,
) -> bool {
    operation(own, viewer, spectator, invisible) && !mod_meteor_client::modules::render::esp::NAMED.get()
}
