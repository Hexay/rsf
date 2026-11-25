//! Steam A2S_INFO responder (Valve's public server-query protocol,
//! developer.valvesoftware.com/wiki/Server_queries), with the 2020 challenge. Vanilla answers
//! through Steamworks on `server.queryport`, the game port when 0; its gametags are built in
//! ServerMgr.UpdateServerInformation (ServerMgr.cs:1835), including `pt<ProtocolId>` (`ptrak`),
//! which a client may use to pick the transport (docs/net/RAKNET.md § Transport choice). A2S_PLAYER and
//! A2S_RULES are not answered.

use std::hash::BuildHasher;
use std::net::SocketAddr;

const HEADER: [u8; 4] = [0xFF; 4];
const INFO_REQUEST: &[u8] = b"TSource Engine Query\0";
const CHALLENGE: u8 = b'A';
const INFO: u8 = b'I';
/// Rust's Steam app id.
const APP_ID: u64 = 252_490;

#[derive(Debug, Clone)]
pub struct QueryInfo {
    pub name: String,
    pub map: String,
    pub game_port: u16,
    pub max_players: u32,
    /// Unix time the server started: vanilla's `born<SaveCreatedTime>` tag.
    pub born: u64,
}

pub struct Responder {
    info: QueryInfo,
    secret: std::collections::hash_map::RandomState,
}

impl Responder {
    pub fn new(info: QueryInfo) -> Self {
        Self {
            info,
            secret: Default::default(),
        }
    }

    /// The reply to one connectionless datagram from `from`, if it is an A2S_INFO request.
    pub fn respond(&self, from: SocketAddr, data: &[u8], players: u32) -> Option<Vec<u8>> {
        let body = data.strip_prefix(&HEADER)?.strip_prefix(INFO_REQUEST)?;
        let want = self.challenge(from);
        if body != want.to_le_bytes() {
            let mut out = HEADER.to_vec();
            out.push(CHALLENGE);
            out.extend_from_slice(&want.to_le_bytes());
            return Some(out);
        }
        Some(self.info_reply(players))
    }

    fn challenge(&self, from: SocketAddr) -> u32 {
        self.secret.hash_one(from) as u32
    }

    /// `S2A_INFO_SRC`: protocol 17, name, map, folder, game, app id, players, max, bots, `d`edicated,
    /// `w`indows, public, no VAC, version, then EDF port + keywords + game id.
    fn info_reply(&self, players: u32) -> Vec<u8> {
        let i = &self.info;
        let mut out = HEADER.to_vec();
        out.extend_from_slice(&[INFO, 17]);
        for s in [i.name.as_str(), &i.map, "rust", "Rust"] {
            cstr(&mut out, s);
        }
        out.extend_from_slice(&((APP_ID & 0xFFFF) as u16).to_le_bytes());
        out.extend_from_slice(&[
            players.min(255) as u8,
            i.max_players.min(255) as u8,
            0,
            b'd',
            b'w',
            0,
            0,
        ]);
        // [inferred] the network protocol: the Steamworks version string is not in the decompile.
        cstr(&mut out, &rsf_net::PROTOCOL.to_string());
        out.push(0x80 | 0x20 | 0x01);
        out.extend_from_slice(&i.game_port.to_le_bytes());
        cstr(&mut out, &self.tags(players));
        out.extend_from_slice(&APP_ID.to_le_bytes());
        out
    }

    /// Vanilla's tag list, uncompressed: `ServerTagCompressor` is not in the decompile [inferred:
    /// it shortens known tags, the client parses the plain ones]. Region empty, queue 0, no
    /// changeset.
    pub fn tags(&self, players: u32) -> String {
        format!(
            "mp{},cp{players},ptrak,qp0,$r,v{},born{},gmrust,cs0,ts8",
            self.info.max_players,
            rsf_net::PROTOCOL,
            self.info.born
        )
    }
}

fn cstr(out: &mut Vec<u8>, s: &str) {
    out.extend(s.bytes().filter(|&b| b != 0));
    out.push(0);
}
