// Ambience's lightning colour: the bolts are drawn by the module.
fn meteor_lightning(value: Vec<horizon_client::gfx::lightning::Bolt>) -> Vec<horizon_client::gfx::lightning::Bolt> {
    if !mod_meteor_client::modules::world::ambience::set_bolts(value.iter().map(|b| (b.at, b.seed))) {
        return value;
    }
    Vec::new()
}
