//! `utils.player.ChatUtils`: `[Meteor] ` messages with `(highlight)` / `(default)` markers.
use mod_api::{ClientHost, Text, text::TextStyle};

pub fn styled(text: &str, color: &str) -> Text {
    piece(text, color, None, None)
}

fn piece(text: &str, color: &str, bold: Option<bool>, underlined: Option<bool>) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.to_owned());
    style.bold = bold;
    style.underlined = underlined;
    Text::literal(text).with_style(style)
}

/// `formatMsg`: the markers switch the style from there on.
fn format_msg(message: &str, default_color: &str) -> Text {
    let mut out = Text::literal("");
    let (mut color, mut bold, mut underline) = (default_color.to_owned(), None, None);
    let mut rest = message;
    let mut pending = String::new();
    while let Some(open) = rest.find('(') {
        let tail = &rest[open..];
        let marker = ["(default)", "(highlight)", "(underline)", "(bold)"].into_iter().find(|m| tail.starts_with(m));
        match marker {
            Some(m) => {
                pending.push_str(&rest[..open]);
                out = out.append(piece(&pending, &color, bold, underline));
                pending.clear();
                match m {
                    "(default)" => color = default_color.to_owned(),
                    "(highlight)" => color = "white".to_owned(),
                    "(underline)" => underline = Some(true),
                    _ => bold = Some(true),
                }
                rest = &tail[m.len()..];
            }
            None => {
                pending.push_str(&rest[..open + 1]);
                rest = &rest[open + 1..];
            }
        }
    }
    pending.push_str(rest);
    out.append(piece(&pending, &color, bold, underline))
}

/// `sendMsg(id, prefixTitle, color, message)`. A message with the same `id` replaces the last one
/// when `delete-chat-feedback` is on.
pub fn send_msg(host: &mut dyn ClientHost, id: &str, prefix: Option<(&str, &str)>, color: &str, message: &str) {
    send_text(host, id, prefix, format_msg(message, color));
}

/// `sendMsg(id, prefixTitle, prefixColor, Component)`
pub fn send_text(host: &mut dyn ClientHost, id: &str, prefix: Option<(&str, &str)>, message: Text) {
    if host.local_player().is_none() {
        return;
    }
    let mut line = Text::literal("").append(
        styled("[", "gray").append(styled("Meteor", "#913DE2")).append(Text::literal("] ")),
    );
    if let Some((title, title_color)) = prefix {
        line = line.append(styled("[", "gray").append(styled(title, title_color)).append(Text::literal("] ")));
    }
    line = line.append(message);
    if !id.is_empty() && crate::systems::config::get().delete_chat_feedback.get() {
        let tag = format!("meteor:{id}");
        host.chat_remove_tagged(&tag);
        let _ = host.chat_line_tagged(&tag, line);
    } else {
        let _ = host.chat_line(line);
    }
}

/// `MeteorClickEvent`: a click that runs one of Meteor's commands. The value carries this session's
/// secret, so no text of a server can.
pub fn command_click(command: &str) -> mod_api::text::TextClick {
    mod_api::text::TextClick::RunCommand(format!("{}{command}", crate::commands::click_mark()))
}

/// `RunnableClickEvent`: a click that runs `f`, with the next tick.
pub fn run_click(f: impl Fn(&mut dyn ClientHost) + 'static) -> mod_api::text::TextClick {
    command_click(&crate::commands::runnable(f))
}

/// `BaritoneUtils.IS_AVAILABLE && message.startsWith(BaritoneUtils.getPrefix())`: no module sees such a message.
pub fn is_path_command(message: &str) -> bool {
    crate::pathing::AVAILABLE && message.starts_with(&crate::pathing::prefix())
}

/// `formatCoords(pos)`. A click runs `#goto x y z` as one of Meteor's commands, so (as in Java) only where both prefixes are
/// the same.
pub fn format_coords([x, y, z]: [f64; 3]) -> Text {
    let text = format_msg(&format!("(highlight)(underline){x:.0}, {y:.0}, {z:.0}(default)"), "gray");
    if !crate::pathing::AVAILABLE {
        return text;
    }
    let mut style = TextStyle::default();
    style.bold = Some(true);
    style.hover = crate::commands::systems::hover(Text::literal("Set as Baritone goal"));
    style.click = Some(command_click(&format!("{}goto {} {} {}", crate::pathing::prefix(), x as i32, y as i32, z as i32)));
    text.with_style(style)
}

pub fn error(host: &mut dyn ClientHost, message: &str) {
    send_msg(host, "", None, "red", message);
}
pub fn info(host: &mut dyn ClientHost, message: &str) {
    send_msg(host, "", None, "gray", message);
}
pub fn info_prefix(host: &mut dyn ClientHost, title: &str, message: &str) {
    send_msg(host, "", Some((title, "light_purple")), "gray", message);
}
pub fn warning_prefix(host: &mut dyn ClientHost, title: &str, message: &str) {
    send_msg(host, "", Some((title, "light_purple")), "yellow", message);
}
pub fn error_prefix(host: &mut dyn ClientHost, title: &str, message: &str) {
    send_msg(host, "", Some((title, "light_purple")), "red", message);
}

/// `sendPlayerMsg(message, addToHistory)`: as if it was typed into chat, so Meteor's commands run and
/// modules see it.
pub fn send_player_msg(host: &mut dyn ClientHost, message: &str, add_to_history: bool) {
    if add_to_history {
        crate::client::add_recent(message);
    }
    if message.starts_with('/') {
        let _ = host.send_chat(message);
        return;
    }
    if crate::commands::from_chat(host, message) {
        return;
    }
    if is_path_command(message) {
        if !crate::pathing::send_chat(host, message) {
            let _ = host.send_chat(message);
        }
        return;
    }
    let mut message = message.to_owned();
    if !crate::modules::send_message(host, &mut message) {
        let _ = host.send_chat(&message);
    }
}
