// BetterTooltips' Hide Flags: a stack's lines with its hidden components, and Meteor's own lines on a stack that hides its tooltip.
fn tooltip_lines(
    game: &Game<'_>,
    stack: &ItemStack,
    nested: bool,
    creative: bool,
    advanced: bool,
    mod_callbacks: bool,
    operation: impl FnOnce(&Game<'_>, &ItemStack, bool, bool, bool, bool) -> Vec<(horizon_client::text::Text, u32)>,
) -> Vec<(horizon_client::text::Text, u32)> {
    use crate::game::api_values::{TryIntoApi, TryIntoEngine};
    use mod_meteor_client::modules::render::better_tooltips as ours;
    let display = horizon_client::item_tooltip::tooltip_display(stack);
    if !display.name_visible(creative) {
        let mut lines = operation(game, stack, nested, creative, advanced, mod_callbacks);
        if lines.is_empty() && !nested && mod_callbacks {
            if let Ok(api) = stack.try_into_api() {
                let host: &dyn mod_api::ClientHost = game;
                for (text, color) in ours::hidden_tooltip(host, &api) {
                    if let Ok(text) = text.try_into_engine(&()) {
                        lines.push((text, color));
                    }
                }
            }
        }
        return lines;
    }
    let hides = stack
        .data()
        .is_some_and(|d| d.ominous_banner || d.other("minecraft:tooltip_display").is_some());
    if !hides || !ours::shows_hidden_components() {
        return operation(game, stack, nested, creative, advanced, mod_callbacks);
    }
    let mut open = stack.clone();
    let data = open.data_mut();
    data.ominous_banner = false;
    data.other.retain(|(key, _)| key != "minecraft:tooltip_display");
    ours::set_whole(stack.try_into_api().ok());
    let lines = operation(game, &open, nested, creative, advanced, mod_callbacks);
    ours::set_whole(None);
    lines
}
