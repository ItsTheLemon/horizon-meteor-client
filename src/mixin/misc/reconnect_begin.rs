// `ServerConnectBeginEvent`: a Realm connects another way.
fn meteor_reconnect_begin(address: &str, player: &str, lan: bool, realm: bool, server_name: Option<&str>) {
    use mod_meteor_client::modules::misc::auto_reconnect::{Connection, connecting};
    mod_meteor_client::modules::misc::discord_presence::connecting();
    if !realm {
        connecting(Connection {
            address: address.to_owned(),
            player: player.to_owned(),
            lan,
            server_name: server_name.map(str::to_owned),
        });
    }
}
