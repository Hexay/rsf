//! Headless client: joins a Rust server (ours, or a local vanilla one the user runs), keeps an
//! entity cache and drives a player with `Tick`s. See docs/client/HEADLESS-CLIENT.md.
//!
//! Split like azalea's client: transport ([`conn`]), handshake ([`join`]), world state
//! ([`world`]), movement ([`movement`]), identity ([`auth`]), glued by [`Client`]. Only loopback
//! targets are accepted ([`target`]).
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod action;
pub mod attack;
pub mod auth;
pub mod bot;
mod client;
pub mod conn;
mod dispatch;
mod drive;
pub mod error;
pub mod gather;
pub mod inventory;
pub mod join;
pub mod movement;
pub mod msg;
pub mod rpc;
pub mod state;
pub mod target;
pub mod world;

pub use action::Action;
pub use attack::MeleeHit;
pub use auth::{Auth, Credentials, DevAuth, LoopbackAuth};
pub use client::{Client, ClientOptions, Report};
pub use error::{ClientError, Result};
pub use join::{JoinOptions, Phase};
pub use state::{Loot, PlayerState};
pub use target::{check_target, resolve_target};
pub use world::{CachedEntity, EntityCache};
