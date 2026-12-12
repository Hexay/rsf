//! `porttags fnlocal [--base REV] [--status F]`: is merge-base(REV, HEAD)..HEAD a fn-local change, the kind
//! `tools/ship.sh --vector` ships on vectors alone (docs/net/VECTOR-LINE.md § Fn-local)? Prints the changed port
//! fns' tags on stdout; each reason it isn't on stderr as `fnlocal: STOP <why>`, exit 1. Exit 3: nothing a
//! vector judges changed. `--status` (a combined RSF_VECTORS_STATUS, tools/vector-status.py) also stops on a
//! changed tag that doesn't pass its vectors (vectors.rs `all_pass`).
//!
//! Conservative by design: anything the replay set must judge (scheduling and invoke order, load and lifecycle,
//! spawn, physics, net send order, shared math, the harness itself) stops it, by path, by tag or by a changed line.

use std::collections::BTreeSet;

use crate::{comments, diff, fns, select, tagline};

/// Non-Rust paths no server binary reads.
const INERT: &[&str] = &["docs/", "research/", "data/vectors/", "data/vector-probes/"];
/// Rust trees whose fns a vector can't vouch for: shared, ordering, lifecycle, net, physics or the judge.
const DENY: &[&str] = &[
    "tools/",
    "crates/rsf-physics/",
    "crates/rsf-physx/",
    "crates/rsf-unity/",
    "crates/rsf-cast/",
    "crates/rsf-net/",
    "crates/rsf-raknet/",
    "crates/rsf-proto/",
    "crates/rsf-port/",
    "crates/rsf-vectors/",
    "crates/rsf-emit/",
    "crates/rsf-nav/",
    "crates/rsf-map/",
    "crates/rsf-assets/",
    "crates/rsf-client/",
    "crates/rsf-game/",
    "crates/rsf-plugins/",
    "crates/rsf-server/src/clocks",
    "crates/rsf-server/src/config",
    "crates/rsf-server/src/conn",
    "crates/rsf-server/src/deep_sea_load",
    "crates/rsf-server/src/deep_sea_spawners",
    "crates/rsf-server/src/determinism",
    "crates/rsf-server/src/director",
    "crates/rsf-server/src/emit",
    "crates/rsf-server/src/item_physics",
    "crates/rsf-server/src/lib.rs",
    "crates/rsf-server/src/lifecycle",
    "crates/rsf-server/src/main.rs",
    "crates/rsf-server/src/math",
    "crates/rsf-server/src/net",
    "crates/rsf-server/src/occlusion",
    "crates/rsf-server/src/persist",
    "crates/rsf-server/src/physics",
    "crates/rsf-server/src/populate",
    "crates/rsf-server/src/probe",
    "crates/rsf-server/src/rand",
    "crates/rsf-server/src/rpc_",
    "crates/rsf-server/src/runtime",
    "crates/rsf-server/src/scenario",
    "crates/rsf-server/src/schedule",
    "crates/rsf-server/src/sim",
    "crates/rsf-server/src/spawn",
    "crates/rsf-server/src/testing",
    "crates/rsf-server/src/vector",
    "crates/rsf-server/src/watch",
];
/// Vanilla methods that are lifecycle, frame scheduling, spawn or network sends themselves.
const DENY_TAG: &[&str] = &[
    "ServerInit", "PostServerLoad", "PostServerInit", "PreServerLoad", "Load", "InitShared", "PostInitShared", "OnSpawned",
    "DoServerDestroy", "DestroyShared", "OnKilled", "Die", "OnDied", "Awake", "Start", "OnEnable", "OnDisable", "OnDestroy",
    "Update", "LateUpdate", "SendAsSnapshot", "SetParent", "OnParentRemoved",
];
/// Method-name prefixes (`Spawn*`), and words anywhere in it (`*Invoke*`), of the same kind.
const DENY_TAG_PREFIX: &[&str] = &["Spawn", "Kill", "FixedUpdate", "SendNetworkUpdate", "SendSnapshot", "ClientRPC", "OnParentChanging"];
const DENY_TAG_WORD: &[&str] = &["Invoke", "Schedule", "Spawn"];
/// Identifiers (as prefixes) in changed code that schedule, spawn, send, touch ECS structure or physics, or walk
/// a hash map: order the vectors don't see.
const DENY_IDENT: &[&str] = &[
    "invoke", "cancel_invoke", "schedule", "spawn", "despawn", "kill", "destroy", "send_network_update", "send_snapshot",
    "client_rpc", "broadcast", "enqueue", "commands", "insert_resource", "remove_resource", "entity_mut", "add_force",
    "set_velocity", "set_angular_velocity", "rigidbody", "physx", "raycast", "sphere_cast", "overlap", "wake_up", "set_parent",
    "HashMap", "HashSet",
];
const DENY_TEXT: &[&str] = &[".insert::<", ".remove::<"];

fn deny_tag(method: &str) -> bool {
    DENY_TAG.contains(&method) || DENY_TAG_PREFIX.iter().any(|p| method.starts_with(p)) || DENY_TAG_WORD.iter().any(|w| method.contains(w))
}

/// The first denied identifier or text in a code line.
fn deny_line(text: &str) -> Option<&str> {
    let ident = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .find(|w| DENY_IDENT.iter().any(|d| w.starts_with(d)));
    ident.or_else(|| DENY_TEXT.iter().copied().find(|t| text.contains(t)))
}

pub fn fnlocal(base: &str, status: Option<&str>) -> Result<u8, String> {
    let mb = diff::git(&["merge-base", base, "HEAD"])?.trim().to_owned();
    let mut stops = Vec::new();
    let mut tags = BTreeSet::new();
    for c in diff::changes(&mb, Some("HEAD"))? {
        let path = c.new.as_deref().or(c.old.as_deref()).unwrap_or_default().to_owned();
        if let Some(why) = path_stop(&path) {
            stops.push(why);
            continue;
        }
        if !path.ends_with(".rs") || select::is_test(&path) {
            continue;
        }
        let (a, b) = (c.old.as_deref().and_then(|p| diff::content(Some(&mb), p)), c.new.as_deref().and_then(|p| diff::content(Some("HEAD"), p)));
        if let (Some(a), Some(b)) = (&a, &b)
            && comments::same_code(a, b)
        {
            continue;
        }
        if c.whole() {
            stops.push(format!("{path}: added, deleted or renamed whole"));
            continue;
        }
        for (src, ranges) in [(&a, &c.old_ranges), (&b, &c.new_ranges)] {
            let Some(src) = src else { continue };
            check_side(&path, src, ranges, &mut tags, &mut stops)?;
        }
    }
    if let Some(st) = status {
        for t in &tags {
            if !crate::vectors::all_pass(st, &BTreeSet::from([t.clone()]))? {
                stops.push(format!("{t}: doesn't pass its vectors (≥ {} pass, no fail/skip/fail-unmodelled) in {st}", crate::vectors::MIN_PASS));
            }
        }
    }
    tags.iter().for_each(|t| println!("{t}"));
    stops.iter().for_each(|s| eprintln!("fnlocal: STOP {s}"));
    if !stops.is_empty() {
        return Ok(1);
    }
    if tags.is_empty() {
        eprintln!("fnlocal: no port fn changed: nothing for the vectors to judge");
        return Ok(3);
    }
    eprintln!("fnlocal: fn-local, {} port fn(s)", tags.len());
    Ok(0)
}

/// Why `path` alone stops it: a denied tree, or a non-Rust file a binary may read.
pub fn path_stop(path: &str) -> Option<String> {
    if INERT.iter().any(|p| path.starts_with(p)) || path.ends_with(".md") {
        return None;
    }
    if let Some(d) = DENY.iter().find(|d| path.starts_with(*d)) {
        return Some(format!("{path}: under {d} (shared, ordering, lifecycle, net, physics or harness code: the replay set judges it)"));
    }
    if !path.ends_with(".rs") || !path.starts_with("crates/") {
        return Some(format!("{path}: not port code (data, config or build files: the replay set judges it)"));
    }
    None
}

/// Each changed line of one side inside a non-denied port fn; its tag joins `tags`.
fn check_side(
    path: &str,
    src: &str,
    ranges: &diff::Ranges,
    tags: &mut BTreeSet<String>,
    stops: &mut Vec<String>,
) -> Result<(), String> {
    let ff = fns::parse(src).map_err(|e| format!("{path}: {e}"))?;
    let lines: Vec<&str> = src.lines().collect();
    for &(lo, hi) in ranges {
        for n in lo..=hi {
            if ff.inert(n) {
                continue;
            }
            let text = lines.get(n - 1).copied().unwrap_or("").trim();
            if text.is_empty() || (text.starts_with("//") && tagline::port_line(text).is_none() && tagline::inlines_line(text).is_none()) {
                continue;
            }
            let Some(f) = ff.enclosing(n, |f| f.tag.is_some()) else {
                stops.push(format!("{path}:{n}: outside any port fn ({})", ff.item(n).unwrap_or("a free line")));
                return Ok(());
            };
            let tag = tagline::name(f.tag.as_deref().unwrap_or_default()).to_owned();
            let method = tag.rsplit_once('.').map_or(tag.as_str(), |(_, m)| m);
            if deny_tag(method) {
                stops.push(format!("{path}:{n}: in {tag}, a lifecycle, scheduling, spawn or send method"));
                return Ok(());
            }
            if n < f.sig_line {
                stops.push(format!("{path}:{n}: {tag}'s attributes or doc tag changed"));
                return Ok(());
            }
            if let Some(m) = deny_line(text) {
                stops.push(format!("{path}:{n}: in {tag}, `{m}` (scheduling, spawn, send, ECS structure, physics or hash order)"));
                return Ok(());
            }
            tags.insert(tag);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(src: &str, ranges: &[(usize, usize)]) -> (BTreeSet<String>, Vec<String>) {
        let (mut t, mut s) = (BTreeSet::new(), Vec::new());
        if let Err(e) = check_side("crates/rsf-ai/src/x.rs", src, &ranges.to_vec(), &mut t, &mut s) {
            s.push(e);
        }
        (t, s)
    }

    const SRC: &str = "struct S { a: u32 }\n\n/// port: Foo.Bar\nfn bar(x: f32) -> f32 {\n    let y = x * 2.0;\n    y\n}\n\n/// port: Foo.ServerInit\nfn init() {\n    let a = 1;\n}\n\nfn helper() -> u32 {\n    3\n}\n\n/// port: Foo.Tick\nfn tick(w: &mut W) {\n    w.invoke(\"x\", 1.0);\n}\n";

    #[test]
    fn body_lines_of_a_port_fn_are_local() {
        let (t, s) = run(SRC, &[(5, 5)]);
        assert!(s.is_empty(), "{s:?}");
        assert_eq!(t, BTreeSet::from(["Foo.Bar".to_owned()]));
    }

    #[test]
    fn non_local_changes_stop() {
        assert!(run(SRC, &[(1, 1)]).1[0].contains("outside any port fn"));
        assert!(run(SRC, &[(15, 15)]).1[0].contains("outside any port fn"));
        assert!(run(SRC, &[(11, 11)]).1[0].contains("lifecycle"));
        assert!(run(SRC, &[(20, 20)]).1[0].contains("`invoke`"));
        assert!(run(SRC, &[(3, 3)]).1[0].contains("doc tag"));
    }

    #[test]
    fn paths() {
        assert!(path_stop("docs/net/VECTOR-LINE.md").is_none());
        assert!(path_stop("data/vectors/server/x/A.B.jsonl").is_none());
        assert!(path_stop("crates/rsf-ai/src/x.rs").is_none());
        assert!(path_stop("crates/rsf-server/src/spawn_group/a.rs").is_some());
        assert!(path_stop("crates/rsf-unity/src/mathf.rs").is_some());
        assert!(path_stop("data/regress/x.toml").is_some());
        assert!(path_stop("Cargo.lock").is_some());
        assert!(path_stop("tools/ship.sh").is_some());
    }
}
