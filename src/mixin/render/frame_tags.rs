// Nametags on item frames: the client API has no accessor for a frame's item, so it is read
// where the game walks its frames for name tags.
fn frame_tags(frame: &horizon_client::entities::ItemFrame) {
    let (lo, hi) = frame.bounds();
    let center: [f64; 3] = std::array::from_fn(|a| (lo[a] + hi[a]) / 2.0);
    let item = frame
        .item
        .as_ref()
        .map(|i| (i.item.to_string(), i.count, i.custom_name()));
    mod_meteor_client::modules::render::nametags::frame(frame.id, frame.glow, center, item);
}
