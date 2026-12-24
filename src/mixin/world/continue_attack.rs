fn meteor_continue_attack() -> std::ops::ControlFlow<()> {
    if mod_meteor_client::interact::breaking() {
        std::ops::ControlFlow::Break(())
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
