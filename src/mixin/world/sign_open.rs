// Meteor's AutoSign cancels `OpenScreenEvent` for the sign editor and writes the sign itself.
fn sign_open(game: &mut Game<'_>, pos: (i32, i32, i32)) -> ::core::ops::ControlFlow<()> {
    if game.remote.is_some() && mod_meteor_client::modules::sign_opening([pos.0, pos.1, pos.2]) {
        return ::core::ops::ControlFlow::Break(());
    }
    ::core::ops::ControlFlow::Continue(())
}
