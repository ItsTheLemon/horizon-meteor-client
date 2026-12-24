// `InteractBlockEvent` (StorageESP), then BuildHeight: a click on the top face at the height limit counts as one on the bottom face.
fn use_item_on(value: horizon_protocol::packets::play::Serverbound) -> horizon_protocol::packets::play::Serverbound {
    match value {
        horizon_protocol::packets::play::Serverbound::UseItemOn(mut p) => {
            mod_meteor_client::modules::block_used([p.pos[0], p.pos[1], p.pos[2]]);
            if let Some(height) = mod_meteor_client::modules::world::build_height::height()
                && p.face as i32 == 1
                && p.pos[1] as f32 + p.cursor[1] as f32 >= height as f32
            {
                p.face = 0;
            }
            horizon_protocol::packets::play::Serverbound::UseItemOn(p)
        }
        other => other,
    }
}
