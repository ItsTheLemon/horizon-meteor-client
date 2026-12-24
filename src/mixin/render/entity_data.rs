// Entity uuids, spawn data and tamed owners, for EntityOwner; statistics for Starscript; map markers for the HUD.
fn entity_data(packet: &C) {
    match packet {
        C::AddEntity(p) => mod_meteor_client::mobs::spawned(p.id as u32, p.uuid, p.data),
        C::SetEntityData(p) => {
            for value in &p.values {
                if let (19, _, horizon_protocol::entity_data::Value::OptUuid(owner)) = value {
                    mod_meteor_client::mobs::owner_data(p.id as u32, *owner);
                }
            }
        }
        C::ContainerSetContent(p) => {
            mod_meteor_client::interact::contents_received(Some(p.container));
        }
        C::SetTime(_) => mod_meteor_client::interact::time_packet(),
        C::AwardStats(p) => mod_meteor_client::systems::trackers::award_stats(&p.stats),
        C::MapItemData(p) => {
            if let Some(list) = &p.decorations {
                let icons = list.iter().map(|d| mod_meteor_client::hud::map::Icon {
                    kind: d.kind,
                    x: d.x,
                    y: d.y,
                    rot: d.rot,
                    name: d.name.as_ref().map(|n| horizon_client::component::name_text(n).plain().to_string()),
                });
                mod_meteor_client::hud::map::note(p.map_id, icons.collect());
            }
        }
        _ => {}
    }
}
