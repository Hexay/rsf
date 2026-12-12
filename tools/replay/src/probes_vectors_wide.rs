//! `--wide` (tools/autoprobe.sh): a probe whose closure the packet doesn't hold whole records a superset.
//! A method rsre stopped at (`frontier`: the depth bound; `shared`: a systems.toml glob it never follows)
//! may write or draw what the packet can't show, and a vector that never recorded a write passes falsely
//! (rsf_vectors::check compares only recorded fields). So such a probe adds `@BaseEntity` (every encodable
//! instance field of each entity node down to BaseEntity, docs/net/PROBES.md § Vectors; a base's field such
//! as AnimatedBuildingBlock.animatorIsOpen is in no `@<Door>`), `@<this type>` for a non-entity `this`,
//! `rng` and `invokes`. Held classes (`engineController.FuelSystem`) stay as the packet names them.

use super::{Keys, Method};

fn incomplete(methods: &[Method]) -> bool {
    methods.iter().any(|m| matches!(m.stop.as_deref(), Some("frontier" | "shared")))
}

/// `Rust.Ai.Gen2.SenseComponent` → `SenseComponent`, `SamSite+ISamSiteTarget` → `ISamSiteTarget`: the tap
/// matches `@Base` against `Type.Name`.
fn short(this_ty: &str) -> &str {
    this_ty.rsplit(['.', '+', '/']).next().unwrap_or(this_ty)
}

/// `entity_this`: the packet shows `this` is an entity (its own fields are BaseNetworkable ones).
pub(super) fn widen(k: &mut Keys, methods: &[Method], this_ty: &str, entity_this: bool) {
    if !incomplete(methods) || this_ty.is_empty() {
        return;
    }
    k.state.insert("@BaseEntity".to_owned());
    if !entity_this {
        k.state.insert(format!("@{}", short(this_ty)));
    }
    k.rng = true;
    k.invokes = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(stop: Option<&str>) -> Method {
        Method {
            key: "A::f()".into(),
            name: "A.f".into(),
            status: "ported".into(),
            rng: Default::default(),
            convars: Vec::new(),
            writes: Vec::new(),
            externals: Vec::new(),
            stop: stop.map(Into::into),
        }
    }

    #[test]
    fn a_whole_closure_stays_narrow() {
        let mut k = Keys::default();
        widen(&mut k, &[m(None)], "Rust.Ai.Gen2.SenseComponent", false);
        assert_eq!(k, Keys::default());
    }

    #[test]
    fn a_cut_closure_records_the_superset() {
        for stop in ["frontier", "shared"] {
            let mut k = Keys::default();
            widen(&mut k, &[m(None), m(Some(stop))], "Rust.Ai.Gen2.SenseComponent", false);
            assert!(k.state.contains("@SenseComponent") && k.state.contains("@BaseEntity") && k.rng && k.invokes, "{stop}");
        }
        let mut k = Keys::default();
        widen(&mut k, &[m(Some("frontier"))], "Door", true);
        assert_eq!(k.state.iter().collect::<Vec<_>>(), ["@BaseEntity"], "an entity's own type is under @BaseEntity");
    }
}
