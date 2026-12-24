// `new ChatScreen(prefix, true)`: `ClientHost::open_chat` never opens its text as a draft (grey italic, one Backspace clears it).
fn meteor_draft_chat(game: &mut Game<'_>, initial: &str, is_draft: bool) -> ::core::ops::ControlFlow<()> {
    if is_draft || !mod_meteor_client::gui::opens_draft() {
        return ::core::ops::ControlFlow::Continue(());
    }
    game.begin_chat_screen_inner(initial, true, false);
    ::core::ops::ControlFlow::Break(())
}
