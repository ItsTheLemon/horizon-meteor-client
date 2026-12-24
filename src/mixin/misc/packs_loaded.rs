// `DownloadedPackSourceMixin.removeInactivePacksTail`
fn meteor_packs_loaded(ok: bool) {
    if ok {
        mod_meteor_client::modules::misc::server_spoof::packs_loaded();
    }
}
