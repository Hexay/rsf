//! Unconnected packets. Integers follow the profile's [`ByteOrder`]; see `format.rs`.

use std::net::SocketAddr;

use bytes::{BufMut, Bytes, BytesMut};

use super::{ByteOrder, Reader, Result, WireError, WriteExt};

pub const ID_UNCONNECTED_PING: u8 = 0x01;
pub const ID_UNCONNECTED_PING_OPEN_CONNECTIONS: u8 = 0x02;
pub const ID_OPEN_CONNECTION_REQUEST_1: u8 = 0x05;
pub const ID_OPEN_CONNECTION_REPLY_1: u8 = 0x06;
pub const ID_OPEN_CONNECTION_REQUEST_2: u8 = 0x07;
pub const ID_OPEN_CONNECTION_REPLY_2: u8 = 0x08;
pub const ID_ALREADY_CONNECTED: u8 = 0x12;
pub const ID_NO_FREE_INCOMING_CONNECTIONS: u8 = 0x14;
pub const ID_CONNECTION_BANNED: u8 = 0x17;
pub const ID_INCOMPATIBLE_PROTOCOL_VERSION: u8 = 0x19;
pub const ID_IP_RECENTLY_CONNECTED: u8 = 0x1a;
pub const ID_UNCONNECTED_PONG: u8 = 0x1c;

/// IPv4 + UDP header bytes that the MTU includes but a datagram payload cannot use.
pub const UDP_OVERHEAD: u16 = 28;
/// The smallest MTU RakNet clients try, and the smallest any IPv4 host must accept.
pub const MIN_MTU: u16 = 576;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pong {
    pub time: i64,
    pub server_guid: u64,
    /// The server's ping response, without the Bedrock length prefix.
    pub data: Bytes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reply1 {
    pub server_guid: u64,
    pub cookie: Option<u32>,
    pub mtu: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request2 {
    pub cookie: Option<u32>,
    pub mtu: u16,
    pub client_guid: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reply2 {
    pub server_guid: u64,
    pub client_addr: SocketAddr,
    pub mtu: u16,
}

fn expect_id(r: &mut Reader, id: u8) -> Result<()> {
    if r.u8()? == id {
        Ok(())
    } else {
        Err(WireError::Malformed("unexpected packet id"))
    }
}

pub fn unconnected_ping(out: &mut BytesMut, o: ByteOrder, time: i64, client_guid: u64) {
    out.put_u8(ID_UNCONNECTED_PING);
    out.put_i64_in(o, time);
    out.put_magic();
    out.put_u64_in(o, client_guid);
}

/// `length_prefix` as in [`crate::Profile::pong_length_prefix`].
pub fn parse_pong(data: &[u8], o: ByteOrder, length_prefix: bool) -> Result<Pong> {
    let mut r = Reader::new(data, o);
    expect_id(&mut r, ID_UNCONNECTED_PONG)?;
    let time = r.i64()?;
    let server_guid = r.u64()?;
    r.magic()?;
    let len = if length_prefix {
        usize::from(r.u16()?)
    } else {
        r.remaining()
    };
    let data = Bytes::copy_from_slice(r.take(len)?);
    Ok(Pong {
        time,
        server_guid,
        data,
    })
}

/// Padded so the datagram plus IP/UDP headers equals `mtu`: the server infers our MTU from its size.
pub fn open_connection_request_1(out: &mut BytesMut, protocol: u8, mtu: u16) {
    let total = usize::from(mtu.saturating_sub(UDP_OVERHEAD));
    out.put_u8(ID_OPEN_CONNECTION_REQUEST_1);
    out.put_magic();
    out.put_u8(protocol);
    out.put_bytes(0, total.saturating_sub(out.len()));
}

pub fn parse_reply_1(data: &[u8], o: ByteOrder) -> Result<Reply1> {
    let mut r = Reader::new(data, o);
    expect_id(&mut r, ID_OPEN_CONNECTION_REPLY_1)?;
    r.magic()?;
    let server_guid = r.u64()?;
    let cookie = if r.bool()? { Some(r.u32()?) } else { None };
    let mtu = r.u16()?;
    Ok(Reply1 {
        server_guid,
        cookie,
        mtu,
    })
}

pub fn open_connection_request_2(
    out: &mut BytesMut,
    o: ByteOrder,
    cookie: Option<u32>,
    server: SocketAddr,
    mtu: u16,
    client_guid: u64,
) {
    out.put_u8(ID_OPEN_CONNECTION_REQUEST_2);
    out.put_magic();
    if let Some(cookie) = cookie {
        out.put_u32_in(o, cookie);
        out.put_u8(0); // client did not solve a security challenge
    }
    out.put_addr(server);
    out.put_u16_in(o, mtu);
    out.put_u64_in(o, client_guid);
}

pub fn parse_reply_2(data: &[u8], o: ByteOrder) -> Result<Reply2> {
    let mut r = Reader::new(data, o);
    expect_id(&mut r, ID_OPEN_CONNECTION_REPLY_2)?;
    r.magic()?;
    let server_guid = r.u64()?;
    let client_addr = r.addr()?;
    let mtu = r.u16()?;
    Ok(Reply2 {
        server_guid,
        client_addr,
        mtu,
    })
}

/// Both ping IDs: "open connections only" is answered the same way.
pub fn is_unconnected_ping(id: u8) -> bool {
    matches!(
        id,
        ID_UNCONNECTED_PING | ID_UNCONNECTED_PING_OPEN_CONNECTIONS
    )
}

/// The ping's timestamp, echoed in the pong.
pub fn parse_unconnected_ping(data: &[u8], o: ByteOrder) -> Result<i64> {
    let mut r = Reader::new(data, o);
    r.u8()?;
    r.i64()
}

/// `length_prefix` as in [`crate::Profile::pong_length_prefix`].
pub fn unconnected_pong(
    out: &mut BytesMut,
    o: ByteOrder,
    time: i64,
    server_guid: u64,
    data: &[u8],
    length_prefix: bool,
) {
    out.put_u8(ID_UNCONNECTED_PONG);
    out.put_i64_in(o, time);
    out.put_u64_in(o, server_guid);
    out.put_magic();
    let data = &data[..data.len().min(usize::from(u16::MAX))];
    if length_prefix {
        out.put_u16_in(o, data.len() as u16);
    }
    out.put_slice(data);
}

/// Returns `(protocol, mtu)`: the client pads the request to its MTU minus IP/UDP headers.
pub fn parse_request_1(data: &[u8]) -> Result<(u8, u16)> {
    let mut r = Reader::new(data, ByteOrder::Big);
    expect_id(&mut r, ID_OPEN_CONNECTION_REQUEST_1)?;
    r.magic()?;
    let protocol = r.u8()?;
    let len = u16::try_from(data.len()).unwrap_or(u16::MAX);
    Ok((protocol, len.saturating_add(UDP_OVERHEAD)))
}

/// With a cookie the reply says "has security", and request 2 must echo the cookie.
pub fn reply_1(out: &mut BytesMut, o: ByteOrder, server_guid: u64, cookie: Option<u32>, mtu: u16) {
    out.put_u8(ID_OPEN_CONNECTION_REPLY_1);
    out.put_magic();
    out.put_u64_in(o, server_guid);
    out.put_u8(u8::from(cookie.is_some()));
    if let Some(cookie) = cookie {
        out.put_u32_in(o, cookie);
    }
    out.put_u16_in(o, mtu);
}

/// A refusal such as [`ID_ALREADY_CONNECTED`] or [`ID_NO_FREE_INCOMING_CONNECTIONS`].
pub fn refusal(out: &mut BytesMut, o: ByteOrder, id: u8, server_guid: u64) {
    out.put_u8(id);
    out.put_magic();
    out.put_u64_in(o, server_guid);
}

pub fn incompatible_protocol(out: &mut BytesMut, o: ByteOrder, protocol: u8, server_guid: u64) {
    out.put_u8(ID_INCOMPATIBLE_PROTOCOL_VERSION);
    out.put_u8(protocol);
    out.put_magic();
    out.put_u64_in(o, server_guid);
}

/// The request carries a cookie only if reply 1 did, and nothing in it says so: pass `with_cookie`
/// as the server sent it.
pub fn parse_request_2(data: &[u8], o: ByteOrder, with_cookie: bool) -> Result<Request2> {
    let mut r = Reader::new(data, o);
    expect_id(&mut r, ID_OPEN_CONNECTION_REQUEST_2)?;
    r.magic()?;
    let cookie = if with_cookie {
        let cookie = r.u32()?;
        r.u8()?; // whether the client solved a security challenge
        Some(cookie)
    } else {
        None
    };
    r.addr()?;
    Ok(Request2 {
        cookie,
        mtu: r.u16()?,
        client_guid: r.u64()?,
    })
}

pub fn reply_2(out: &mut BytesMut, o: ByteOrder, server_guid: u64, client: SocketAddr, mtu: u16) {
    out.put_u8(ID_OPEN_CONNECTION_REPLY_2);
    out.put_magic();
    out.put_u64_in(o, server_guid);
    out.put_addr(client);
    out.put_u16_in(o, mtu);
    out.put_u8(0); // no encryption
}
