// `PacketEvent.Receive` for PacketCanceller and PacketLogger: the packets as they come from the
// connection, before any of them is decoded or applied. This is `receive_credited_backlog` with a
// look at each event.
fn meteor_packets_in(remote: &mut Remote, events: &mut VecDeque<(Received, Instant)>) -> ::core::ops::ControlFlow<()> {
    if !mod_meteor_client::client::watches_packets() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let now = Instant::now();
    for receipt in remote.session.poll() {
        let (event, credit) = receipt.into_parts();
        if let Some(event) = crate::game::remote::meteor_misc::arrives(event) {
            events.push_back((remote.received(event, credit), now));
        }
    }
    ::core::ops::ControlFlow::Break(())
}
