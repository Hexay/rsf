//! The tokio driver over real loopback sockets, our client against our server.

use std::error::Error;
use std::time::Duration;

use bytes::Bytes;
use rsf_raknet::driver::{ClientHandle, ServerHandle};
use rsf_raknet::{
    Config, DisconnectReason, Event, Priority, Profile, Reliability, ServerConfig, ServerEvent,
};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

async fn next<T>(rx: &mut UnboundedReceiver<T>) -> Result<T> {
    Ok(timeout(Duration::from_secs(10), rx.recv())
        .await?
        .ok_or("event channel closed")?)
}

#[tokio::test]
async fn client_and_server_talk_over_loopback() -> Result {
    let (server, mut server_events) =
        ServerHandle::bind("127.0.0.1:0".parse()?, ServerConfig::new(7, Profile::RUST)).await?;
    let (client, mut client_events) =
        ClientHandle::connect(server.local_addr(), Config::new(9, Profile::RUST)).await?;

    assert_eq!(
        next(&mut client_events).await?,
        Event::Connected { mtu: 1400 }
    );
    let ServerEvent::Connected {
        addr: peer,
        guid: 9,
        mtu: 1400,
    } = next(&mut server_events).await?
    else {
        return Err("expected the client to connect".into());
    };

    let big = Bytes::from(
        (0..1 << 20)
            .map(|i: u32| (i % 253) as u8 | 0x80)
            .collect::<Vec<_>>(),
    );
    assert!(client.send(
        big.clone(),
        Reliability::ReliableOrdered,
        0,
        Priority::Normal
    ));
    assert!(server.send(
        peer,
        big.clone(),
        Reliability::ReliableOrdered,
        2,
        Priority::Normal
    ));
    assert_eq!(
        next(&mut server_events).await?,
        ServerEvent::Message(peer, big.clone())
    );
    assert_eq!(next(&mut client_events).await?, Event::Message(big));

    client.close();
    assert_eq!(
        next(&mut client_events).await?,
        Event::Disconnected(DisconnectReason::LocalClose)
    );
    assert_eq!(
        next(&mut server_events).await?,
        ServerEvent::Disconnected(peer, DisconnectReason::ClientClosed)
    );
    client.shutdown().await?;
    server.shutdown().await?;
    Ok(())
}
