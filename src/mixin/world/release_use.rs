// HighwayBuilder draws a bow with the use key up (`drawingBow`).
fn release_use() -> ::core::ops::ControlFlow<()> {
    if mod_meteor_client::interact::holds_use() {
        return ::core::ops::ControlFlow::Break(());
    }
    ::core::ops::ControlFlow::Continue(())
}
