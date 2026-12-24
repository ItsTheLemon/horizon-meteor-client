// LocalPlayerMixin.modifyPortalTransitionEffect (Portals): as if no screen were open.
fn meteor_portals(value: bool) -> bool {
    value || mod_meteor_client::modules::player::portals::active()
}
