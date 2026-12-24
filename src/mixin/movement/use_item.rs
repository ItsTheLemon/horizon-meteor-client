// `InteractItemEvent`, before `MultiPlayerGameMode.useItem` does anything.
fn use_item(hand: Hand) -> ::core::ops::ControlFlow<bool> {
    crate::game::remote::meteor_motion::on_use_item(hand)
}
