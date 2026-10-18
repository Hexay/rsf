use super::*;

const A2S_INFO: &[u8] = b"\xFF\xFF\xFF\xFFTSource Engine Query\0";

#[test]
fn connectionless_datagrams_reach_the_caller_only_when_enabled() {
    let mut net = Net::new(config());
    assert!(net.raw(addr(4000), BytesMut::from(A2S_INFO)).is_empty());
    assert_eq!(net.server.poll_event(), None, "ignored by default");

    let mut net = Net::new(ServerConfig {
        pass_connectionless: true,
        ..config()
    });
    assert!(net.raw(addr(4000), BytesMut::from(A2S_INFO)).is_empty());
    assert_eq!(
        net.server.poll_event(),
        Some(ServerEvent::Unconnected(
            addr(4000),
            Bytes::from_static(A2S_INFO)
        ))
    );
    net.server
        .send_unconnected(addr(4000), Bytes::from_static(b"\xFF\xFF\xFF\xFFI"));
    assert_eq!(
        net.server.poll_transmit(net.now),
        Some((addr(4000), Bytes::from_static(b"\xFF\xFF\xFF\xFFI")))
    );
}
