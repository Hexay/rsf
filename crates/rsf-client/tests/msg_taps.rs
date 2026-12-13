//! The `msg` gate check: every vanilla capture under out/tap through the message layer
//! (docs/client/MESSAGES.md § Gate). Prints the lines tools/client-gate.sh and
//! tools/client-queue/msg.py read.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use rsf_client::msg::census;
use rsf_client::msg::report::{Tally, captures};

#[test]
fn captures_decode_without_errors() {
    let found = captures(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/tap"));
    if found.is_empty() {
        println!("msg taps: SKIPPED, no captures under out/tap");
        return;
    }
    let mut tally = Tally::default();
    for path in &found {
        tally.add_capture(path).expect("reading a capture");
    }
    println!("{}", tally.summary());
    for (name, seen, layout, writer) in tally.open() {
        println!("msg open:\t{name}\t{seen}\t{layout}\t{writer}");
    }

    let rpc_errors: Vec<String> = tally
        .rpc
        .iter()
        .filter(|(_, s)| s.errors > 0)
        .map(|(id, s)| format!("{} ({id}): {} of {}: {:?}", census().get(*id).map_or("?", |n| &n.name), s.errors, s.seen, s.first_error))
        .collect();
    assert!(rpc_errors.is_empty(), "RPC arguments that did not read to the last byte:\n{}", rpc_errors.join("\n"));
    let undecodable: Vec<_> = tally.messages.iter().filter(|(_, s)| s.errors > 0).collect();
    assert!(undecodable.is_empty(), "messages rsf-net could not decode: {undecodable:?}");
    let console_errors: Vec<_> = tally.console.iter().filter(|(_, s)| s.errors > 0).collect();
    assert!(console_errors.is_empty(), "typed console commands that did not parse: {console_errors:?}");

    let t = tally.totals();
    assert_eq!(t.errors, 0);
    assert_eq!(t.typed + t.layout + t.unknown, t.rpc_messages, "every RPC is typed, layout-read or unknown");
}
