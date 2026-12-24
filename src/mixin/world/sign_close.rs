// Meteor's AutoSign reads the text of every `ServerboundSignUpdatePacket`; the mod API has no
// bytes of outgoing packets, so it is taken where the editor closes.
fn sign_close(game: &mut Game<'_>) {
    if game.remote.is_some() {
        if let Some(edit) = &game.sign_edit {
            let lines: [String; 4] = ::core::array::from_fn(|i| edit.lines[i].to_string());
            mod_meteor_client::modules::sign_sent(lines, edit.front);
        }
    }
}
