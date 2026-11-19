use rsf_server::rcon::hub::*;
use std::sync::Arc;
use rsf_server::rcon::bans::{Bans, IpNetwork};

#[test]
fn a_client_that_stops_reading_is_dropped_at_the_cap() {
    let hub = Hub::new(Bans::default());
    let (id, _rx) = hub.add("127.0.0.1".parse().unwrap());
    let msg: Arc<str> = Arc::from("x");
    for _ in 0..MAX_PENDING {
        hub.send(id, msg.clone());
    }
    assert_eq!(hub.client_count(), 1);
    hub.broadcast(msg);
    assert_eq!(hub.client_count(), 0);
}

#[test]
fn ban_kicks_matching_clients() {
    let hub = Hub::new(Bans::default());
    let (_a, _ra) = hub.add("10.0.0.5".parse().unwrap());
    let (_b, _rb) = hub.add("11.0.0.5".parse().unwrap());
    hub.ban(IpNetwork::parse("10.0.0.0/8").unwrap());
    assert_eq!(hub.client_count(), 1);
}
