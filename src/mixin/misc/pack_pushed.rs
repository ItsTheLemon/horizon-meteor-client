// `ServerSpoof.onPacketReceive`, and the push of a pack accepted in its chat line.
fn meteor_pack_pushed(game: &mut Game<'_>, p: &ResourcePackPush) -> ::core::ops::ControlFlow<()> {
    use mod_meteor_client::modules::misc::server_spoof::{Pack, pack_pushed};
    if crate::game::remote::meteor_misc::ACCEPTED_PACK.take() {
        game.server_packs.packs.push(p.id, &p.url, parse_sha1(&p.hash));
        return ::core::ops::ControlFlow::Break(());
    }
    if pack_pushed(Pack { id: p.id, url: p.url.clone(), hash: p.hash.clone(), required: p.required }) {
        for status in [action::ACCEPTED, action::DOWNLOADED, action::SUCCESSFULLY_LOADED] {
            game.send_pack_status(p.id, status);
        }
        return ::core::ops::ControlFlow::Break(());
    }
    ::core::ops::ControlFlow::Continue(())
}
