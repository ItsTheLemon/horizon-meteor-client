// The longer chat history is not one of the sent messages. BetterChat's drawing of the chat goes through
// here too: `chat_draw.rs` calls with nothing to add, for the lines are private to this module.
fn meteor_chat_recent(chat: &mut Chat, message: &str) -> ::core::ops::ControlFlow<()> {
    use mod_meteor_client::modules::misc::better_chat::{self as ours, Head, PlayerFace, head_room as room_of};
    use ::core::ops::ControlFlow;
    chat.history_capacity = ours::own_capacity(chat.history_capacity);
    let Some(canvas) = ours::take_canvas().filter(|_| message.is_empty()) else {
        return ControlFlow::Continue(());
    };
    // SAFETY: `chat_draw.rs` made it of this type, and waits for this call.
    let (batch, atlas, ticks, focused, offset) =
        unsafe { &mut *(canvas as *mut (&mut HudBatch, &HudAtlas, f32, bool, [f32; 2])) };
    let (ticks, focused, offset) = (*ticks, *focused, *offset);
    let height = batch.height as i32;
    let room = room_of();
    // the rows of the lines that start a message, as `layout` places them, and whose head they get
    let o = &chat.options;
    let bottom = hud_layout::floor((height - 40) as f32 / o.scale as f32);
    let max_width = hud_layout::ceil(o.width_px() as f32 / o.scale as f32);
    let up = (8.0 * (o.line_spacing + 1.0) - 4.0 * o.line_spacing + 0.5).floor() as i32;
    let entry = o.line_height();
    let visible = chat.lines.len().saturating_sub(chat.scroll).min(chat.lines_per_page(focused));
    let mut heads = Vec::new();
    for i in 0..visible {
        let line = &chat.lines[i + chat.scroll];
        // the older neighbour belongs to the same message: not the first line
        if chat.lines.get(i + chat.scroll + 1).is_some_and(|l| ::std::sync::Arc::ptr_eq(&l.message, &line.message)) {
            continue;
        }
        if let Some(head) = ours::head(&line.content.plain(), line.message.as_ptr() as usize) {
            heads.push((bottom - i as i32 * entry - up, head));
        }
    }
    let mut out = Vec::new();
    if offset != [0.0; 2] {
        out.push(GuiDraw::Push(vec![PoseOp::Translate(offset[0], offset[1])]));
    }
    // the scale and x the poses around a draw come to
    let mut poses = vec![(1.0, 0.0)];
    for draw in chat.layout(height, ticks, focused) {
        match draw {
            // the queued messages' own line stands below `bottom`
            GuiDraw::Text { text, x, y, color, shadow } if y <= bottom => {
                match heads.iter().find(|h| h.0 == y).map(|h| h.1) {
                    Some(Head::Texture(id)) => {
                        if let Ok(id) = mod_api::Identifier::parse(id) {
                            out.push(GuiDraw::Texture { id, x: 0, y, w: 8, h: 8, uv: [0.0, 0.0], src: [64, 64], tex: [64, 64], color });
                        }
                    }
                    Some(Head::Player(uuid)) => {
                        // the players' skins are the game's: `chat_draw.rs` paints these
                        let (scale, left) = poses.last().copied().unwrap_or((1.0, 0.0));
                        ours::face(PlayerFace { uuid, y, offset, scale, left, color });
                    }
                    None => {}
                }
                out.push(GuiDraw::Text { text, x: x + room, y, color, shadow });
            }
            // the scroll bar moves aside, and the lines' background reaches as far
            GuiDraw::Fill { x0, y0, x1, y1, color } if x0 >= max_width + 4 => {
                out.push(GuiDraw::Fill { x0: x0 + room, y0, x1: x1 + room, y1, color });
            }
            GuiDraw::Fill { x0, y0, x1, y1, color } if x1 >= max_width => {
                out.push(GuiDraw::Fill { x0, y0, x1: x1 + room, y1, color });
            }
            other => {
                match &other {
                    GuiDraw::Push(ops) => {
                        let mut pose = poses.last().copied().unwrap_or((1.0, 0.0));
                        for op in ops {
                            match op {
                                PoseOp::Scale(x, _) => pose = (pose.0 * x, pose.1 / x),
                                PoseOp::Translate(x, _) => pose.1 += x,
                                _ => {}
                            }
                        }
                        poses.push(pose);
                    }
                    GuiDraw::Pop => {
                        poses.pop();
                    }
                    _ => {}
                }
                out.push(other);
            }
        }
    }
    let restricted = focused && chat.abilities.any_restriction();
    if restricted {
        out.extend(chat.restricted_prompt(&atlas.font, height));
    }
    if focused && chat.search_prompt {
        out.extend(chat.search_prompt(&atlas.font, height, if restricted { 2 } else { 1 }));
    }
    if offset != [0.0; 2] {
        out.push(GuiDraw::Pop);
    }
    hud_layout::paint(batch, atlas, &out);
    ControlFlow::Break(())
}
