// `disable-eating-animation`: the arm's place is left, as for any held-up item, and the chewing's bob (`hand_item.rs`).
fn hand_eat(value: horizon_client::first_person::ItemPose) -> horizon_client::first_person::ItemPose {
    use horizon_client::first_person::ItemPose;
    use mod_meteor_client::modules::render::hand_view;
    hand_view::BOB.set(0.0);
    match value {
        ItemPose::Eat { remaining, duration, partial } if hand_view::config().is_some_and(|c| c.disable_eating) => {
            let time = remaining - partial + 1.0;
            if time / duration < 0.8 {
                hand_view::BOB.set(((time / 4.0 * std::f32::consts::PI).cos() * 0.1).abs());
            }
            ItemPose::Using
        }
        value => value,
    }
}
