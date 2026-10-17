//! Sans-IO RakNet, wire-compatible with stock RakNet 4.x and with the two forks we care about:
//! Facepunch's (Rust, [`Profile::RUST`]) and Mojang's (Bedrock, [`Profile::BEDROCK`]).
//!
//! Forked from acacia-raknet @ cbebe75 (`C:\Users\Hexay\acacia\acacia\crates\acacia-raknet`);
//! every flavour difference lives in [`Profile`], so the fork can go back upstream.
//!
//! [`Client`] and [`Server`] never touch a socket: feed them received datagrams and timer expiries,
//! then drain datagrams to send and events. [`driver`] runs them on tokio sockets.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

mod client;
mod conn;
#[cfg(feature = "tokio")]
pub mod driver;
mod profile;
mod reliability;
mod server;
mod types;
pub mod wire;

pub use client::Client;
pub use profile::Profile;
pub use reliability::{CHANNELS, RecvError, RecvLimits};
pub use server::{PeerStats, Server, ServerConfig, ServerEvent};
pub use types::{Config, DisconnectReason, Event, Priority};
pub use wire::WireError;
pub use wire::datagram::Reliability;
pub use wire::offline::{Pong, parse_pong, unconnected_ping};
