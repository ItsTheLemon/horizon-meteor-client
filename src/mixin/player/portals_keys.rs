// Portals: Horizon refuses to open the inventory inside a portal, vanilla shuts it a tick later.
fn meteor_portals_keys() -> ::core::ops::ControlFlow<bool> {
    if mod_meteor_client::modules::player::portals::active() {
        return ::core::ops::ControlFlow::Break(false);
    }
    ::core::ops::ControlFlow::Continue(())
}
