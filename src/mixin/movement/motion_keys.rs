// `KeyboardInput.tick`: the keys modules hold, and Meteor's mixins on it.
fn motion_keys(game: &Game<'_>, value: horizon_client::sprint::Keys) -> horizon_client::sprint::Keys {
    crate::game::remote::meteor_motion::on_keys(game, value)
}
