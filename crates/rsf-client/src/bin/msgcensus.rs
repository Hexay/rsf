//! `msgcensus [--taps out/tap] [--out docs/client/MESSAGES.md]`: the census of client-bound
//! messages × what the local captures hold × what rsf-client decodes, as the tracked table.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use rsf_client::msg::report::{Tally, captures, console_is_typed, depth_of, layout_label};
use rsf_client::msg::send::CALLS;
use rsf_client::msg::{Depth, census, typed};

const HEAD: &str = "\
# Client-bound messages

Generated: `cargo run --profile sim -p rsf-client --no-default-features --bin msgcensus`. Do not edit;
change `crates/rsf-client/src/bin/msgcensus.rs`. The state these decode into: crates/rsf-client/README.md.

## Census

`rsre xref <build> clientrpcs --json > data/client-rpc/<build>/clientrpcs.json` reads the server DLLs: every
call of a `BaseEntity.ClientRPC` overload, its RPC name (the string given to the `RpcTarget` factory before
it) and its argument layout (the `NetWrite` calls of that overload). rsf-client embeds the file
(`msg::census`). Seen = client-bound messages in the local captures (`out/tap/*/tap.jsonl`, docs/net/TAP.md).

## Layouts

Arguments follow the entity id and name id raw, little-endian, in order. `str` = `u32` byte length + UTF-8;
`bytes` = raw bytes with no length (the length is an earlier argument, or the rest of the packet);
`id` = `u64` (entity, item or container); `player` = `u64` userid; `list<T>` = `i32` count + items;
`proto:T` = one protobuf message written bare, so always last. A name sent with several layouts lists each.

Decoded: `typed` = an event of `msg::Event` with named fields, read strictly (wrong length or trailing
bytes is an error); `layout` = read strictly by the census layout into `Event::Rpc`, fields unnamed.
The writer column is one server method that sends it (`+n` more in the census).

## Gate

`task client:gate` check `msg` (tools/client-gate.sh `check_msg`, ratchet data/client-gate/msg.toml) runs
rsf-client's `msg_*` tests: every capture through the decoders with zero errors, typed fraction by message
count, client-sent builders byte-equal to captured client packets, and the decoders against rsf-server's
writers in-process (tests/msg_server.rs). Open names by capture frequency: `task client:queue`, lane M.
";

fn main() -> ExitCode {
    let mut taps = PathBuf::from("out/tap");
    let mut out = PathBuf::from("docs/client/MESSAGES.md");
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match (arg.as_str(), args.next()) {
            ("--taps", Some(v)) => taps = v.into(),
            ("--out", Some(v)) => out = v.into(),
            _ => {
                eprintln!("usage: msgcensus [--taps DIR] [--out FILE]");
                return ExitCode::from(2);
            }
        }
    }
    let mut tally = Tally::default();
    for path in captures(&taps) {
        if let Err(e) = tally.add_capture(&path) {
            eprintln!("msgcensus: {}: {e}", path.display());
            return ExitCode::from(2);
        }
    }
    let text = render(&tally);
    if let Err(e) = std::fs::write(&out, text) {
        eprintln!("msgcensus: {}: {e}", out.display());
        return ExitCode::from(2);
    }
    println!("{}", tally.summary());
    println!("wrote {}", out.display());
    ExitCode::SUCCESS
}

fn percent(part: u64, whole: u64) -> String {
    if whole == 0 { "-".into() } else { format!("{:.1} %", part as f64 * 100.0 / whole as f64) }
}

fn render(tally: &Tally) -> String {
    let t = tally.totals();
    let mut s = String::from(HEAD);
    // `write!` to a String cannot fail.
    let _ = write!(
        s,
        "\n## Totals\n\nServer build {build}: {named} RPC names ({layouts} name × layout rows, {unnamed} layouts under a run-time name), \
{named_typed} typed.\nCaptures ({n}): {caps}.\n{rpcs} RPC messages of {kinds} names: {typed} typed ({typed_pct}), {layout} by layout, \
{unknown} unknown, {errors} errors. {kinds_typed} of the {kinds} names seen are typed.\n",
        build = rsf_client::msg::census::BUILD,
        named = t.named,
        layouts = census().names().iter().map(|n| n.sent.len()).sum::<usize>(),
        unnamed = census().unnamed.len(),
        named_typed = t.named_typed,
        n = tally.captures.len(),
        caps = tally.captures.join(", "),
        rpcs = t.rpc_messages,
        kinds = t.kinds_seen,
        typed = t.typed,
        typed_pct = percent(t.typed, t.rpc_messages),
        layout = t.layout,
        unknown = t.unknown,
        errors = t.errors,
        kinds_typed = t.kinds_typed,
    );
    message_types(&mut s, tally);
    console(&mut s, tally);
    sent(&mut s, tally);
    rpcs(&mut s, tally);
    s
}

fn message_types(s: &mut String, tally: &Tally) {
    s.push_str("\n## Message types\n\nClient-bound, by `Message.Type`; all decode in rsf-net (`capcheck`).\n\n| Type | Seen | Undecodable |\n|---|---:|---:|\n");
    let mut rows: Vec<_> = tally.messages.iter().collect();
    rows.sort_by(|a, b| b.1.seen.cmp(&a.1.seen).then_with(|| a.0.cmp(b.0)));
    for (ty, seen) in rows {
        let _ = writeln!(s, "| {ty} | {} | {} |", seen.seen, seen.errors);
    }
}

fn console(s: &mut String, tally: &Tally) {
    s.push_str("\n## Console commands\n\nRun on the client by the server (`msg::console`); typed = a `ConsoleEvent` other than `Other`.\n\n| Command | Seen | Decoded |\n|---|---:|---|\n");
    let mut names: Vec<&str> = tally.console.keys().map(String::as_str).collect();
    for typed in ["note.inv", "note.craft_add", "note.craft_start", "note.craft_done", "note.craft_fasttracked", "chat.add", "chat.add2", "gametip.showtoast_translated", "baseplayer.showserverrestartwarning"] {
        if !names.contains(&typed) {
            names.push(typed);
        }
    }
    names.sort_by_key(|n| (std::cmp::Reverse(tally.console.get(*n).map_or(0, |c| c.seen)), *n));
    for name in names {
        let seen = tally.console.get(name).map_or(0, |c| c.seen);
        let _ = writeln!(s, "| {name} | {seen} | {} |", if console_is_typed(name) { "typed" } else { "split" });
    }
}

fn sent(s: &mut String, tally: &Tally) {
    s.push_str("\n## Client-sent\n\n`msg::send`: `Call` (server-bound RPCs, by handler) and `Command` (console). Seen = sent by the captured clients; every seen one a builder covers is rebuilt byte-equal (tests/msg_send.rs).\n\n| Handler | Id | Seen |\n|---|---:|---:|\n");
    for (handler, id) in CALLS {
        let _ = writeln!(s, "| {handler} | {id} | {} |", tally.sent_rpc.get(id).copied().unwrap_or(0));
    }
    let other: u64 = tally.sent_rpc.iter().filter(|(id, _)| CALLS.iter().all(|c| c.1 != **id)).map(|(_, n)| n).sum();
    let _ = writeln!(s, "\nServer-bound RPCs seen without a `Call`: {other} messages (attacks, placement, tree and marker requests: `action`, `attack`, `gather`).");
    s.push_str("\n| Command sent | Seen |\n|---|---:|\n");
    for (name, n) in &tally.sent_console {
        let _ = writeln!(s, "| {name} | {n} |");
    }
}

fn rpcs(s: &mut String, tally: &Tally) {
    s.push_str("\n## RPCs\n\n| RPC | Id | Layout | Writer | Seen | Decoded |\n|---|---:|---|---|---:|---|\n");
    let mut names = census().names();
    names.sort_by_key(|n| (std::cmp::Reverse(tally.rpc.get(&n.id).map_or(0, |r| r.seen)), n.name.to_lowercase()));
    for named in names {
        let layouts: Vec<String> = named.sent.iter().map(|sent| layout_label(&sent.layout)).collect();
        let def = typed().find(|d| d.name.eq_ignore_ascii_case(&named.name));
        let callers = named.callers().count();
        let writer = def.map(|d| d.writer).or_else(|| named.callers().next()).unwrap_or("?");
        let more = if callers > 1 { format!(" +{}", callers - 1) } else { String::new() };
        let depth = match depth_of(named.id) {
            Some(Depth::Typed) => "typed",
            _ => "layout",
        };
        let seen = tally.rpc.get(&named.id).map_or(0, |r| r.seen);
        let _ = writeln!(s, "| {} | {} | `{}` | {writer}{more} | {seen} | {depth} |", named.name, named.id, layouts.join("` `"));
    }
    if !census().unnamed.is_empty() {
        s.push_str("\nSent under a name built at run time (read by neither path):\n\n");
        for sent in &census().unnamed {
            let _ = writeln!(s, "- `{}` from {}", layout_label(&sent.layout), sent.callers.join(", "));
        }
    }
}
