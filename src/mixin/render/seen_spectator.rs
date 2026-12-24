// See `seen_open.rs`.
fn seen_spectator(value: bool) -> bool {
    value || mod_meteor_client::modules::render::esp::SEEN.get()
}
