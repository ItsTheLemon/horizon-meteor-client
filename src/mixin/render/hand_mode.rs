// `swing-mode`: which hand the player's swing animates.
fn hand_mode(value: Hand) -> Hand {
    match mod_meteor_client::modules::render::hand_view::swing_off_hand() {
        Some(true) => Hand::Off,
        Some(false) => Hand::Main,
        None => value,
    }
}
