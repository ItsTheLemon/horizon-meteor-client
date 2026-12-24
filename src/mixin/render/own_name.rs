// NameProtect over the player's own head.
fn meteor_own_name(value: String) -> String {
    mod_meteor_client::modules::player::name_protect::replace_name(&value).unwrap_or(value)
}
