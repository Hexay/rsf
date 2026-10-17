//! Connected-mode control messages (frame bodies). Integers follow the profile's [`ByteOrder`].

use std::net::{Ipv4Addr, SocketAddr};

use bytes::{BufMut, Bytes, BytesMut};

use super::{ByteOrder, Reader, Result, WriteExt};

pub const ID_CONNECTED_PING: u8 = 0x00;
pub const ID_CONNECTED_PONG: u8 = 0x03;
pub const ID_CONNECTION_REQUEST: u8 = 0x09;
pub const ID_CONNECTION_REQUEST_ACCEPTED: u8 = 0x10;
pub const ID_NEW_INCOMING_CONNECTION: u8 = 0x13;
pub const ID_DISCONNECTION_NOTIFICATION: u8 = 0x15;

/// Fills the unused slots of the internal address lists.
const UNASSIGNED: SocketAddr = SocketAddr::new(std::net::IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0);

pub fn connection_request(o: ByteOrder, client_guid: u64, time: i64) -> Bytes {
    let mut out = BytesMut::with_capacity(18);
    out.put_u8(ID_CONNECTION_REQUEST);
    out.put_u64_in(o, client_guid);
    out.put_i64_in(o, time);
    out.put_u8(0); // no security
    out.freeze()
}

/// Returns the server's timestamp. The address list's length depends on the peer's build, so we
/// skip straight to the two trailing timestamps.
pub fn parse_request_accepted(data: &[u8], o: ByteOrder) -> Result<i64> {
    let mut r = Reader::new(data, o);
    r.u8()?;
    r.addr()?;
    r.u16()?;
    while r.remaining() > 16 {
        r.addr()?;
    }
    r.i64()?;
    r.i64()
}

/// Returns the client's timestamp, echoed in the acceptance.
pub fn parse_connection_request(data: &[u8], o: ByteOrder) -> Result<i64> {
    let mut r = Reader::new(data, o);
    r.u8()?;
    r.u64()?;
    r.i64()
}

fn put_internal_addresses(out: &mut BytesMut, count: usize) {
    for _ in 0..count {
        out.put_addr(UNASSIGNED);
    }
}

/// `internal_addresses` as in [`crate::Profile::internal_addresses`].
pub fn connection_request_accepted(
    o: ByteOrder,
    client: SocketAddr,
    request_time: i64,
    time: i64,
    internal_addresses: usize,
) -> Bytes {
    let mut out = BytesMut::with_capacity(10 + 7 * (internal_addresses + 1) + 16);
    out.put_u8(ID_CONNECTION_REQUEST_ACCEPTED);
    out.put_addr(client);
    out.put_u16_in(o, 0); // system index
    put_internal_addresses(&mut out, internal_addresses);
    out.put_i64_in(o, request_time);
    out.put_i64_in(o, time);
    out.freeze()
}

/// `internal_addresses` as in [`crate::Profile::internal_addresses`].
pub fn new_incoming_connection(
    o: ByteOrder,
    server: SocketAddr,
    ping_time: i64,
    pong_time: i64,
    internal_addresses: usize,
) -> Bytes {
    let mut out = BytesMut::with_capacity(8 + 7 * (internal_addresses + 1) + 16);
    out.put_u8(ID_NEW_INCOMING_CONNECTION);
    out.put_addr(server);
    put_internal_addresses(&mut out, internal_addresses);
    out.put_i64_in(o, ping_time);
    out.put_i64_in(o, pong_time);
    out.freeze()
}

pub fn connected_ping(o: ByteOrder, time: i64) -> Bytes {
    let mut out = BytesMut::with_capacity(9);
    out.put_u8(ID_CONNECTED_PING);
    out.put_i64_in(o, time);
    out.freeze()
}

pub fn connected_pong(o: ByteOrder, ping_time: i64, pong_time: i64) -> Bytes {
    let mut out = BytesMut::with_capacity(17);
    out.put_u8(ID_CONNECTED_PONG);
    out.put_i64_in(o, ping_time);
    out.put_i64_in(o, pong_time);
    out.freeze()
}

/// Returns the timestamp of a connected ping, or the echoed ping time of a pong.
pub fn parse_timestamp(data: &[u8], o: ByteOrder) -> Result<i64> {
    let mut r = Reader::new(data, o);
    r.u8()?;
    r.i64()
}

pub fn disconnection_notification() -> Bytes {
    Bytes::from_static(&[ID_DISCONNECTION_NOTIFICATION])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_accepted_skips_any_address_count() {
        for (o, count) in [(ByteOrder::Big, 20), (ByteOrder::Little, 10)] {
            let accepted =
                connection_request_accepted(o, "1.2.3.4:5".parse().unwrap(), 111, 222, count);
            assert_eq!(parse_request_accepted(&accepted, o).unwrap(), 222);
        }
    }

    #[test]
    fn accepted_roundtrips_with_the_client_parser() {
        let o = ByteOrder::Little;
        let request = connection_request(o, 5, 111);
        let echoed = parse_connection_request(&request, o).unwrap();
        let accepted =
            connection_request_accepted(o, "1.2.3.4:5".parse().unwrap(), echoed, 222, 10);
        assert_eq!(parse_request_accepted(&accepted, o).unwrap(), 222);
    }
}
