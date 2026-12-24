// NoRender drop-spawn-packets: listed entities are never added to the client's level.
fn no_spawn_packets(game: &Game<'_>, packet: &C) -> ::core::ops::ControlFlow<Result<()>> {
    use mod_meteor_client::modules::render::no_render::{listed, on};
    if let C::AddEntity(p) = packet
        && on(|v| &v.drop_spawn_packets)
        && game
            .remote
            .as_ref()
            .and_then(|r| r.builtin.get("minecraft:entity_type")?.name(p.kind))
            .is_some_and(|kind| listed(|v| &v.entities, kind))
    {
        return ::core::ops::ControlFlow::Break(Ok(()));
    }
    ::core::ops::ControlFlow::Continue(())
}
