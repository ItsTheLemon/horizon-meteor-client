// `.server`: the command tree's plugins and the server's motd.
fn meteor_server_packets(game: &Game<'_>, packet: &C) {
    match packet {
        C::Commands(p) => {
            let root = p.nodes.get(p.root.max(0) as usize);
            let names = root.into_iter().flat_map(|r| &r.children).filter_map(|c| p.nodes.get((*c).max(0) as usize));
            mod_meteor_client::commands::info::command_tree(names.map(|n| n.name.as_str()));
        }
        C::ServerData(p) => {
            let lang = game.remote.as_ref().map(|r| r.lang.clone()).unwrap_or_default();
            mod_meteor_client::commands::info::server_data(plain(&p.motd, &lang));
        }
        C::Sound(p) if mod_meteor_client::commands::notebot::recording() => {
            if let Some(name) = game.remote_sound_name(&p.sound) {
                let range = p.sound.1.as_ref().and_then(|s| s.1);
                mod_meteor_client::commands::notebot::sound(&name, range, p.pitch);
            }
        }
        C::AddEntity(p) => {
            let kind = game.remote.as_ref().and_then(|r| r.registries.name("minecraft:entity_type", p.kind));
            if kind.is_some_and(|k| *k == *"minecraft:eye_of_ender") {
                mod_meteor_client::commands::items::eye_added(p.id as u32, p.position);
            }
        }
        _ => {}
    }
}
