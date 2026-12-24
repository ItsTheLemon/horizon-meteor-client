// PlayerMixin: with Sprint's keep-sprint an attack neither slows the player nor ends the sprint.
fn keep_sprint() -> ::core::ops::ControlFlow<()> {
    if mod_meteor_client::motion::stop_sprinting() {
        ::core::ops::ControlFlow::Continue(())
    } else {
        ::core::ops::ControlFlow::Break(())
    }
}
