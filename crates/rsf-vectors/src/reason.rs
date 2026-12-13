//! Why a vector can't run: `<kind>: <key>[ | <detail>]`, the text of an `Outcome::Skip` (docs/net/BOARD.md §
//! Reasons). The board groups on `<kind>: <key>`, so the key holds nothing that varies per vector (no net id,
//! value or position): that goes in the detail. The first blocker is the reason; [`also`] adds the others.

use std::fmt::Display;

const DETAIL: &str = " | ";

macro_rules! kinds {
    ($($(#[$doc:meta])* $f:ident = $kind:literal;)*) => {
        /// The closed set of kinds.
        pub const KINDS: &[&str] = &[$($kind),*];
        $($(#[$doc])* pub fn $f(key: impl Display) -> String {
            format!("{}: {key}", $kind)
        })*
    };
}

kinds! {
    /// Our port has no body: the port tag, or the callee's when a callee is what's missing.
    unported = "unported";
    /// A body nothing can call: the type or shape of our signature in the way (`env rsf_ai::Env`, `closure param`).
    no_invoker = "no-invoker";
    /// A recorded value our side can't read: the C# type, or `<crate>::<Type>` of our param when it has no decoder.
    no_decoder = "no-decoder";
    /// A return or out value of ours with no recorded form: the C# type.
    no_encoder = "no-encoder";
    /// The vector lacks state the fn reads: `<C# type>.<member>` or `arg <C# type>`.
    unrecorded = "unrecorded";
    /// Recorded, but the bench can't build it: `<C# type>.<member>`.
    not_settable = "not-settable";
    /// A field of ours with no known vanilla counterpart: `<crate>::<Type>.<field>`.
    unmapped = "unmapped";
    /// An emitted body's member without a binding.
    unbound = "unbound";
    /// Needs Unity itself: the engine call.
    engine = "engine";
}

/// `reason` with a per-vector detail.
pub fn detail(reason: String, d: impl Display) -> String {
    let sep = if reason.contains(DETAIL) { "; " } else { DETAIL };
    format!("{reason}{sep}{d}")
}

/// `reason` with a further blocker, itself a reason.
pub fn also(reason: String, other: &str) -> String {
    detail(reason, format!("also {}", group(other)))
}

/// `<kind>: <key>`.
pub fn group(reason: &str) -> &str {
    reason.split_once(DETAIL).map_or(reason, |(g, _)| g)
}

/// (kind, key) of a reason in this format; `None` for any other text.
pub fn parse(reason: &str) -> Option<(&str, &str)> {
    let (kind, key) = group(reason).split_once(": ")?;
    (KINDS.contains(&kind) && !key.trim().is_empty()).then_some((kind, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_detail_never_reaches_the_group() {
        let r = also(detail(not_settable("Door.flags"), "ours 8200, vanilla 8"), &detail(unrecorded("Door.owner"), 7));
        assert_eq!(r, "not-settable: Door.flags | ours 8200, vanilla 8; also unrecorded: Door.owner");
        assert_eq!(parse(&r), Some(("not-settable", "Door.flags")));
        assert_eq!(parse(&unmapped("rsf_ai::Livestock.hunger")), Some(("unmapped", "rsf_ai::Livestock.hunger")));
    }

    #[test]
    fn other_texts_dont_parse() {
        assert_eq!(parse("no invoker (signature)"), None);
        assert_eq!(parse("arg x: not a net id: 5"), None);
        assert_eq!(parse("unported: "), None);
    }
}
