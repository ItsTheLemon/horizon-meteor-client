// `BundleMouseActionsMixin`: the wheel reaches every item of a bundle, not only those it shows.
fn meteor_bundle_wheel(game: &mut Game<'_>, x: f64, y: f64) -> ::core::ops::ControlFlow<bool> {
    use ::core::ops::ControlFlow::{Break, Continue};
    if !mod_meteor_client::modules::misc::inventory_tweaks::uncap_bundle_scrolling() {
        return Continue(());
    }
    let Some(slot) = game.inventory_target().0 else { return Break(false) };
    if !game.bundle_slot(slot) {
        return Break(false);
    }
    let stack = game.slot_mut(slot).clone();
    let items = game.items();
    let Some(bundle) = stack.filter(|s| items.get(&s.item).is_some_and(|i| i.bundle)) else { return Break(false) };
    let count = bundle.data().map_or(0, |d| d.bundle_contents.len());
    if count == 0 {
        return Break(false);
    }
    let (wheel_x, wheel_y) = game.bundle_mouse.wheel.on_mouse_scroll(x, y);
    let wheel = if wheel_y == 0 { -wheel_x } else { wheel_y };
    if wheel != 0 {
        let selected = bundle.data().map_or(-1, |d| d.bundle_selected.0);
        let next = ScrollWheelHandler::next_selection(f64::from(wheel), selected, count as i32);
        if next != selected {
            game.select_bundle(slot, next);
        }
    }
    Break(true)
}
