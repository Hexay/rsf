//! A static field of a class the hand binding has no impl for, for the generated `field_bind.rs`:
//! the vector harness's static path (`watch::Static`, vanilla's `Type.field`), else the convar
//! backed by that field (convars.json `source`). Same gotcha as part.rs: the harness restores
//! statics through these paths, so a run that used one is marked ([`EcsCx::via_registry`]).
//! A convar-backed static carries its C# initialiser (`static_get_or`, rsre's ConvarDefaults.cs)
//! for a world whose `ConsoleVars` lacks it, as hand ports pass `def` (conn::convars::float).

use rsf_emit::unbound;

use super::EcsCx;
use super::part::PartVal;
use crate::probe::inventory;
use crate::watch::Static;

impl EcsCx<'_> {
    pub(super) fn static_get<T: PartVal>(&mut self, path: &str) -> T {
        self.via_registry = true;
        let v = crate::vector::fields::read_static_or_convar(&self.world, path).unwrap_or_else(|| unbound(&format!("static {path}")));
        T::from_json(self, &v, path)
    }

    pub(super) fn static_get_or<T: PartVal>(&mut self, path: &str, def: T) -> T {
        self.via_registry = true;
        match crate::vector::fields::read_static_or_convar(&self.world, path) {
            Some(v) => T::from_json(self, &v, path),
            None => def,
        }
    }

    pub(super) fn static_set<T: PartVal>(&mut self, path: &str, v: T) {
        self.via_registry = true;
        let json = v.to_json(self);
        let set = inventory::iter::<Static>().find(|s| s.path == path).and_then(|s| s.set).unwrap_or_else(|| unbound(&format!("static {path}: no setter")));
        let _untraced = crate::probe::muted();
        set(&mut self.world, &json).unwrap_or_else(|err| unbound(&format!("static {path}: {err}")));
    }
}
