// The swing of the hand that swings, with `sword-slash` and the hands' progress.
fn hand_swing(value: f32, game: &Game<'_>) -> f32 {
    let Some(c) = mod_meteor_client::modules::render::hand_view::config() else { return value };
    let items = game.visible_hand_items();
    let off = game.swing.attack_hand() == Hand::Off;
    if c.sword_slash && !off && items[0].as_ref().is_some_and(|s| s.item.ends_with("_sword")) {
        return 0.0;
    }
    if off && items[1].is_some() {
        return value + c.off_swing;
    }
    if !off && items[0].is_some() {
        return value + c.main_swing;
    }
    value
}
