//! A record's text → the cause the board groups on: what one fix would have to touch, with nothing that varies
//! per vector. Skips are rsf_vectors::reason texts, or older ones mapped here; failures are check.rs's and save.rs's.

use rsf_vectors::reason;

/// A skip text's `<kind>: <key>`, a member without its node's concrete type.
pub fn skip(why: &str) -> String {
    let c = keyed(why);
    match c.strip_prefix("not-settable: ") {
        Some(k) => reason::not_settable(member(k)),
        None => c,
    }
}

/// `RHIB.x` → `*.x`, `Telephone storageBox.x` → `* storageBox.x`: mostly one inherited field, so one fix.
fn member(at: &str) -> String {
    match at.split_once([' ', '.']) {
        Some((ty, _)) if ty != "component" && ty.starts_with(char::is_uppercase) => format!("*{}", &at[ty.len()..]),
        _ => at.to_owned(),
    }
}

fn keyed(why: &str) -> String {
    if let Some((kind, key)) = reason::parse(why) {
        let key = key.strip_suffix(" not recorded").map(|k| reason::unrecorded(clean(k)));
        return key.unwrap_or_else(|| format!("{kind}: {}", clean(reason::group(why).split_once(": ").map_or("", |(_, k)| k))));
    }
    old_skip(why).unwrap_or_else(|| format!("unclassified: {}", clean(why)))
}

/// A failure text that says the harness couldn't compare, not that ours differs: its cause as a skip.
pub fn gap(why: &str) -> Option<String> {
    why.ends_with(", no proto schema").then(|| reason::no_decoder("node save (the harness loads no proto schema)"))
}

/// A fail-unmodelled's `<first unbuilt field>; <fail>`: the field as the skip it would be.
pub fn unbuilt(why: &str) -> String {
    skip(why.split_once("; ").map_or(why, |(field, _)| field))
}

/// Texts written before reason.rs.
fn old_skip(why: &str) -> Option<String> {
    if why.starts_with("no invoker") {
        return Some(reason::no_invoker("rsf-server signature (param not named)"));
    }
    if why.starts_with("signature: ") {
        return Some(reason::no_decoder("rsf-server param (type not named)"));
    }
    if let Some(c) = why.strip_suffix(" not located from its host") {
        return Some(reason::not_settable(clean(c)));
    }
    if why.starts_with("net id ") && why.ends_with(" not built") {
        return Some(reason::unrecorded("net id of this or a node"));
    }
    if let Some(m) = why.strip_prefix("emit-unbound: ") {
        return Some(reason::unbound(clean(m)));
    }
    if let Some(l) = why.strip_prefix("leaf not recorded: ") {
        return Some(reason::unrecorded(clean(l)));
    }
    if matches!(why, "no this" | "no this id" | "node without a net id") || why.ends_with("(no net id)") {
        return Some(reason::unrecorded("net id of this or a node"));
    }
    if why == "graph at the probe's node cap" {
        return Some(reason::unrecorded("nodes past the probe's cap"));
    }
    if let Some((x, _)) = why.split_once(" not in graph").or_else(|| why.split_once(" is not graphed")) {
        return Some(reason::unrecorded(clean(x)));
    }
    if let Some(x) = why.strip_suffix(" (engine)") {
        return Some(reason::engine(clean(x)));
    }
    if let Some((member, rest)) = why.strip_prefix("pre ").and_then(|w| w.split_once(": ")) {
        let kind = if rest.contains("recorded") || rest.starts_with("net id ") { reason::unrecorded } else { reason::not_settable };
        return Some(kind(clean(member)));
    }
    if let Some((node, _)) = why.strip_prefix("node ").and_then(|w| w.split_once(": no save")) {
        return Some(reason::unrecorded(format!("save of {}", clean(node))));
    }
    if let Some((x, _)) = why.split_once(" not recorded") {
        return Some(reason::unrecorded(clean(x)));
    }
    if let Some((x, _)) = why.strip_prefix("arg ").and_then(|w| w.split_once(": ")) {
        return Some(reason::no_decoder(format!("arg {}", clean(x))));
    }
    if let Some((x, _)) = why.split_once(" is the engine") {
        return Some(reason::engine(clean(x)));
    }
    why.strip_suffix(" not ported").map(|x| reason::unported(clean(x)))
}

/// A failure's cause: the first differing thing. One of the fn's own (its return, its draws) names the fn `f`;
/// a field, callee or panic site is shared by every fn that hits it.
pub fn fail(f: &str, why: &str) -> String {
    if let Some((_, site)) = why.split_once("port panicked at ") {
        return format!("panic: {}", site.split(" | ").next().unwrap_or(site));
    }
    if why.starts_with("port panicked") {
        return format!("panic: {f} (no site)");
    }
    if why.starts_with("ret: ") {
        return format!("return: {f}");
    }
    if why.starts_with("Random.state: ") {
        return format!("random draws: {f}");
    }
    if let Some(k) = why.strip_prefix("static ") {
        return format!("static: {}", clean(k.split(": ").next().unwrap_or(k)));
    }
    if why.starts_with("callees (any order)") {
        return format!("callees: {f}");
    }
    if let Some((_, c)) = why.strip_prefix("call ").and_then(|w| w.split_once(' ')) {
        return call(c);
    }
    let Some((at, _)) = why.split_once(": vanilla") else { return format!("unclassified: {}", clean(why)) };
    let at = clean(at);
    match at.strip_suffix(" invokes") {
        Some(ty) => format!("pending invokes: {ty}"),
        None if !at.contains('.') && !at.contains(' ') => format!("killed or not: {at}"),
        None => format!("field: {}", member(&at)),
    }
}

/// `vanilla A#1 ours B#2`, `A.arg: vanilla …`, `A ret: vanilla …` (check.rs compare_calls).
fn call(c: &str) -> String {
    if let Some(c) = c.strip_prefix("vanilla ") {
        let (v, o) = c.split_once(" ours ").unwrap_or((c, "none"));
        let name = |s: &str| s.split('#').next().unwrap_or(s).to_owned();
        return match (name(v).as_str(), name(o).as_str()) {
            (v, "none") => format!("callee missing: {v}"),
            ("none", o) => format!("callee extra: {o}"),
            (v, o) if v == o => format!("callee on another entity: {v}"),
            (v, o) => format!("callee: {v}, ours {o}"),
        };
    }
    format!("callee: {}", clean(c.split(": vanilla").next().unwrap_or(c)))
}

/// Net ids, indices, hex words and numbers out: `Door#12.flags` → `Door.flags`.
fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.trim().chars().peekable();
    let mut prev = ' ';
    while let Some(c) = it.next() {
        let digits = |x: &char| x.is_ascii_hexdigit() || *x == 'x';
        if c == '#' && it.peek().is_some_and(char::is_ascii_digit) {
            while it.next_if(char::is_ascii_digit).is_some() {}
        } else if c.is_ascii_digit() && !(prev.is_alphanumeric() || prev == '_') {
            while it.next_if(|x| digits(x) || *x == '.').is_some() {}
            out.push('N');
        } else {
            out.push(c);
        }
        prev = c;
    }
    out.chars().take(110).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_old_and_new_land_on_one_key() {
        assert_eq!(skip("not-settable: Door.flags | ours 8200, vanilla 8"), "not-settable: *.flags");
        assert_eq!(skip("pre Door.flags: not settable (ours 8200, vanilla 8)"), "not-settable: *.flags");
        assert_eq!(skip("unported: DoorManipulator.FindDoor not recorded"), "unrecorded: DoorManipulator.FindDoor");
        assert_eq!(skip("node BaseCorpse#21406: no save, no prefabID"), "unrecorded: save of BaseCorpse");
        assert_eq!(skip("pre Minicopter.creatorEntity: net id 3602 not built"), "unrecorded: Minicopter.creatorEntity");
        assert_eq!(skip("emit-unbound: A.b"), "unbound: A.b");
        assert_eq!(skip("ModularCarOven not ported"), "unported: ModularCarOven");
        assert_eq!(skip("nav gate callees (engine)"), "engine: nav gate callees");
        assert_eq!(skip("module's car not in graph"), "unrecorded: module's car");
        assert_eq!(skip("signature: t"), "no-decoder: rsf-server param (type not named)");
        assert_eq!(skip("component TriggerHurtEx not located from its host"), "not-settable: component TriggerHurtEx");
        assert_eq!(unbuilt("pre Door.flags: not settable; Door#1.x: vanilla 1 ours 2"), "not-settable: *.flags");
        assert!(gap("saved node, no proto schema").is_some() && gap("ret: vanilla 1 ours 2").is_none());
        assert_eq!(skip("seat 7 of 0x3f80 odd"), "unclassified: seat N of N odd");
    }

    #[test]
    fn fails_name_the_shared_thing() {
        assert_eq!(fail("A.b", "Door#12.flags: vanilla 8 ours 9"), "field: *.flags");
        assert_eq!(fail("A.b", "BasePlayer#12 basePlayer.metabolism.health: vanilla 8 ours 9; x: vanilla 1 ours 2"), "field: * basePlayer.metabolism.health");
        assert_eq!(fail("A.b", "Door#12: vanilla killed it ours kept it"), "killed or not: Door");
        assert_eq!(fail("A.b", "Door#12 invokes: vanilla [] ours [\"x\"]"), "pending invokes: Door");
        assert_eq!(fail("A.b", "ret: vanilla 1 ours none"), "return: A.b");
        assert_eq!(fail("A.b", "call 2: vanilla C.d#Some(3) ours none"), "callee missing: C.d");
        assert_eq!(fail("A.b", "call 0 C.d.amount: vanilla 1 ours 2"), "callee: C.d.amount");
        assert_eq!(fail("A.b", "port panicked at crates/x/src/a.rs:7 | index out"), "panic: crates/x/src/a.rs:7");
    }
}
