// BetterTooltips' Hide Flags (`TooltipDisplayMixin`): the game's bundle picture on a bundle that hides it.
fn tooltip_bundle(
    game: &mut Game<'_>,
    stack: &ItemStack,
    lines: Vec<(horizon_client::text::Text, u32)>,
    images: Vec<TooltipImage>,
    screen: (f32, f32),
    operation: impl FnOnce(&mut Game<'_>, &ItemStack, Vec<(horizon_client::text::Text, u32)>, Vec<TooltipImage>, (f32, f32)) -> Option<Vec<Element>>,
) -> Option<Vec<Element>> {
    use mod_meteor_client::modules::render::better_tooltips as ours;
    let display = stack.data().and_then(|d| d.other("minecraft:tooltip_display"));
    let hides = display.and_then(|d| d.get("hide_tooltip")).is_some_and(|t| !matches!(t, horizon_core::nbt::Tag::Byte(0)));
    let listed = match display.and_then(|d| d.get("hidden_components")) {
        Some(horizon_core::nbt::Tag::List(all)) => all.iter().any(|t| match t {
            horizon_core::nbt::Tag::String(id) => id.to_string_lossy().trim_start_matches("minecraft:") == "bundle_contents",
            _ => false,
        }),
        _ => false,
    };
    if !ours::uncovers_bundle(hides, listed) {
        return operation(game, stack, lines, images, screen);
    }
    let mut open = stack.clone();
    open.data_mut().other.retain(|(key, _)| key != "minecraft:tooltip_display");
    operation(game, &open, lines, images, screen)
}
