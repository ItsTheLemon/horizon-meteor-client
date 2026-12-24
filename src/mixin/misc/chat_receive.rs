// BetterChat's `onMessageReceive`, for each message on its way into the chat.
fn meteor_chat_receive(chat: &mut Chat, message: &mut Message) -> ::core::ops::ControlFlow<()> {
    use ::core::ops::ControlFlow;
    use mod_meteor_client::modules::misc::better_chat as ours;
    // NameProtect
    let mut renamed = false;
    let mut spans = message.content.spans.clone();
    for span in &mut spans {
        if let Some(text) = mod_meteor_client::modules::player::name_protect::replace_name(&span.text) {
            span.text = text;
            renamed = true;
        }
    }
    if renamed {
        message.content = Text::from_spans(spans);
    }
    if let Some(want) = ours::capacity(chat.history_capacity) {
        chat.history_capacity = want;
    }
    let size = chat.history_capacity();
    chat.messages.truncate(size);
    chat.lines.truncate(size);
    ours::adding(message.source == ChatSource::Player);
    if !chat.abilities.shows(message.source) {
        return ControlFlow::Continue(());
    }
    let Some(act) = ours::receive(&message.content.plain()) else {
        return ControlFlow::Continue(());
    };
    if act.cancel {
        chat.next_key = None;
        ours::added();
        return ControlFlow::Break(());
    }
    if act.anti_clear {
        let mut spans = message.content.spans.clone();
        for span in &mut spans {
            if let Some(text) = ours::unclear(&span.text) {
                span.text = text;
            }
        }
        message.content = Text::from_spans(spans);
    }
    if let Some(depth) = act.depth {
        let plain = message.content.plain();
        let same = chat
            .messages
            .iter()
            .take(depth)
            .enumerate()
            .find_map(|(i, m)| ours::repeated(&plain, &m.content.plain()).map(|count| (i, count)));
        if let Some((index, count)) = same {
            let start: usize = chat.messages.iter().take(index).map(|m| m.wrapped).sum();
            let end = (start + chat.messages[index].wrapped).min(chat.lines.len());
            if start < end {
                chat.lines.drain(start..end);
            }
            chat.messages.remove(index);
            let count = String::from(" (") + &count.to_string() + ")";
            message.content = message.content.clone().append(Text::literal(count).with_color(text::GRAY));
        }
    }
    if let Some(time) = act.timestamp {
        let time = Text::literal(time).with_color(text::GRAY);
        message.content = Text::empty().append(time).append(message.content.clone());
    }
    ControlFlow::Continue(())
}
