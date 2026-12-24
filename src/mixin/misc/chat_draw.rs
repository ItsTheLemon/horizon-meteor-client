// BetterChat's player heads: the chat is drawn with room for them (`chat_recent.rs`), then the players' faces.
fn meteor_chat_draw(
    game: &mut Game<'_>,
    batch: &mut HudBatch,
    now: f32,
    focused: bool,
    offset: [f32; 2],
) -> ::core::ops::ControlFlow<()> {
    use horizon_client::hud_layout::{GuiDraw, PoseOp};
    use mod_meteor_client::modules::misc::better_chat as ours;
    if ours::head_room() == 0 {
        return ::core::ops::ControlFlow::Continue(());
    }
    {
        let mut canvas: (&mut HudBatch, &horizon_client::hud::HudAtlas, f32, bool, [f32; 2]) =
            (&mut *batch, &game.gui.atlas, now, focused, offset);
        ours::set_canvas(&mut canvas as *mut _ as *mut ());
        game.ui.chat.add_recent("");
    }
    for f in ours::take_faces() {
        let draws = [
            GuiDraw::Push(vec![PoseOp::Scale(f.scale, f.scale), PoseOp::Translate(f.left, 0.0)]),
            GuiDraw::PlayerFace { uuid: f.uuid, x: 0, y: f.y, size: 8, hat: true, flip: false, color: f.color },
            GuiDraw::Pop,
        ];
        game.native_gui_paint(batch, &draws, f.offset);
    }
    ::core::ops::ControlFlow::Break(())
}
