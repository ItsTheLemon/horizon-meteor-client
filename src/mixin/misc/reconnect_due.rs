// Each frame on the title screens: what the server list's pings said (for `.server`), where the
// disconnected screen's last button is, and `tryConnecting` once its countdown is over.
fn meteor_reconnect_due(game: &mut Game<'_>) {
    use horizon_client::multiplayer::{Ping, Screen};
    use mod_meteor_client::modules::misc::auto_reconnect as ours;
    if let Some(horizon_client::title::Mode::Multiplayer(screen)) = game.title.as_ref().map(|t| &t.mode) {
        match screen {
            Screen::List { pings, .. } => {
                if let Ok(pings) = pings.lock() {
                    for (address, ping) in pings.iter() {
                        if let Ping::Ok { motd, version, .. } = ping {
                            mod_meteor_client::client::note_ping(
                                address,
                                mod_meteor_client::client::Pinged { version: version.clone(), motd: motd.plain() },
                            );
                        }
                    }
                }
            }
            Screen::Disconnected { .. } => {
                let [w, h] = ours::size();
                ours::set_below(screen.buttons(w, h).last().map(|b| [b.0, b.1, b.2]));
            }
            _ => {}
        }
    }
    if let Some(c) = ours::due()
        && let Err(e) = game.connect_server_with_options(&c.address, &c.player, None, c.lan, false, c.server_name.as_deref())
    {
        eprintln!("[Meteor] Could not reconnect: {e}");
    }
}
