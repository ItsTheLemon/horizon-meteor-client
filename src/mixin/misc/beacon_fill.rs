// `BeaconScreenMixin.onExtractBackground`: covers the pyramid pictures.
fn meteor_beacon_fill(game: &Game<'_>, batch: &mut HudBatch) {
    if mod_meteor_client::modules::misc::better_beacons::is_active() {
        let (x, y) = game.inventory_origin(batch);
        batch.fill(&game.gui.atlas, x + SHIFT + 10.0, y + 7.0, 210.0, 91.0, 0xFF21_2121);
    }
}
