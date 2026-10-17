use super::*;

const LE: crate::wire::ByteOrder = crate::wire::ByteOrder::Little;

fn rust_net() -> Net {
    Net::new(ServerConfig::new(1, Profile::RUST))
}

#[test]
fn rust_client_connects_at_1400_without_a_cookie() {
    let mut net = rust_net();
    let reply_1 = net.raw(addr(50001), {
        let mut out = BytesMut::new();
        o::open_connection_request_1(&mut out, 6, 1400);
        out
    });
    let parsed = o::parse_reply_1(&reply_1[0], LE).unwrap();
    assert_eq!(
        parsed,
        o::Reply1 {
            server_guid: 1,
            cookie: None,
            mtu: 1400
        }
    );

    let client = net.join(50000);
    net.run(6);
    assert_eq!(
        net.events,
        [ServerEvent::Connected {
            addr: addr(50000),
            guid: 50000,
            mtu: 1400
        }]
    );
    assert_eq!(net.client_events(client), [Event::Connected { mtu: 1400 }]);
    assert_eq!(net.clients[client].1.server_guid(), Some(1));
}

fn hex(s: &str) -> BytesMut {
    let s: String = s.split_whitespace().collect();
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect::<Vec<_>>()[..]
        .into()
}

/// Request 2 and the first ConnectionRequest datagram of Facepunch's native client, as captured.
#[test]
fn the_native_clients_handshake_is_accepted() {
    let mut net = rust_net();
    let from = addr(52411);
    let req2 = hex("07 00ffff00fefefefefdfdfdfd12345678 0480fffffeccbb 7805 b1146b770400100a");
    let reply_2 = net.raw(from, req2);
    assert_eq!(reply_2.len(), 1);
    let request = hex("84 83af6d77 000000 40 9000 000000 09 b1146b770400100a bab7240100000000 00");
    net.server.handle_datagram(net.now, from, request.freeze());
    assert!(
        net.server.peers.contains_key(&from),
        "the request ended the handshake"
    );
    net.now += Duration::from_millis(20);
    net.server.handle_timeout(net.now);
    let out: Vec<Bytes> = std::iter::from_fn(|| net.server.poll_transmit(net.now))
        .map(|(_, d)| d)
        .collect();
    assert!(
        out.iter().any(|d| d[0] == 0x84) && out.iter().any(|d| d[0] == 0xc0),
        "{out:02x?}"
    );
}

#[test]
fn a_bedrock_client_is_told_protocol_6() {
    let mut net = rust_net();
    let refused = net.raw(addr(50000), request_1(1400));
    let mut want = BytesMut::new();
    o::incompatible_protocol(&mut want, LE, 6, 1);
    assert_eq!(refused, [want.freeze()]);
}

#[test]
fn channels_priorities_and_a_3_mib_message_reach_a_rust_server() {
    let mut net = rust_net();
    let client = net.join(50000);
    net.run(6);
    net.client_events(client);
    let c = &mut net.clients[client].1;
    assert!(
        !c.send(
            Bytes::from_static(b"\x8c"),
            Reliability::ReliableOrdered,
            32,
            Priority::Normal
        ),
        "no channel 32"
    );
    let big = Bytes::from(
        (0..3 << 20)
            .map(|i: u32| (i % 251) as u8 | 0x80)
            .collect::<Vec<_>>(),
    );
    assert!(c.send(
        big.clone(),
        Reliability::ReliableOrdered,
        0,
        Priority::Normal
    ));
    for ch in [0u8, 5, 31] {
        assert!(c.send(
            Bytes::from(vec![0x8d, ch]),
            Reliability::ReliableOrdered,
            ch,
            Priority::Normal
        ));
    }
    assert!(c.send(
        Bytes::from_static(b"\x8ekick"),
        Reliability::Reliable,
        0,
        Priority::Immediate
    ));
    net.run(400);
    let got: Vec<Bytes> = net.events[1..]
        .iter()
        .filter_map(|e| match e {
            ServerEvent::Message(_, m) => Some(m.clone()),
            _ => None,
        })
        .collect();
    let small = |ch: u8| Bytes::from(vec![0x8d, ch]);
    let want = [
        Bytes::from_static(b"\x8ekick"),
        big,
        small(0),
        small(5),
        small(31),
    ];
    let shape = |v: &[Bytes]| v.iter().map(|m| (m[0], m.len())).collect::<Vec<_>>();
    assert_eq!(shape(&got), shape(&want));
    assert!(
        got == want,
        "the immediate message overtook the 3 MiB one; the rest kept queue order"
    );
}
