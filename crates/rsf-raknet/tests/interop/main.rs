//! Interop against Facepunch's native RakNet.dll (report 10, test plan step 2), headless and on
//! loopback. Every test is ignored by default and fails, not skips, without `RSF_RAKNET_DLL`:
//! `RSF_RAKNET_DLL=<...>\RakNet.dll cargo test -p rsf-raknet --test interop -- --ignored --nocapture`
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod ffi;
mod link;
mod sides;
mod traffic;
mod vs_native_client;
mod vs_native_server;
mod wire_shapes;
