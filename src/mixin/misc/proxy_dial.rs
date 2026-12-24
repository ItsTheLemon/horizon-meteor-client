// The enabled proxy carries every connection to a server, the server list's pings too. Without an answer
// from the proxy there is no connection: it never falls back to a direct one.
fn meteor_proxy_dial(
    host: &str,
    port: u16,
    timeout: Duration,
    relayed: bool,
) -> ::core::ops::ControlFlow<horizon_protocol::Result<(Connection, String, u16)>> {
    use ::core::ops::ControlFlow;
    use ::std::net::ToSocketAddrs;
    if !mod_meteor_client::systems::proxies::enabled() {
        return ControlFlow::Continue(());
    }
    let open = || -> horizon_protocol::Result<(Connection, String, u16)> {
        let (addresses, host, port) = if relayed {
            ((host, port).to_socket_addrs()?.collect::<Vec<_>>(), host.to_owned(), port)
        } else {
            let (host, port) = horizon_protocol::server_redirect(host, port);
            (horizon_protocol::resolve_server_addresses(&host, port)?, host, port)
        };
        let mut last = ::std::io::Error::from(::std::io::ErrorKind::NotFound);
        for address in addresses {
            match mod_meteor_client::systems::proxies::dial(address, timeout) {
                Some(Ok(stream)) => {
                    let connection = Connection::from_stream(stream)?;
                    return Ok((connection, host, port));
                }
                Some(Err(e)) => last = e,
                None => {}
            }
        }
        Err(last.into())
    };
    ControlFlow::Break(open())
}
