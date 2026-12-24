// TridentItemMixin: `isInWaterOrRain()` of `use` and `releaseUsing`.
fn riptide_dry(value: bool) -> bool {
    value || mod_meteor_client::motion::riptide_out_of_water()
}
