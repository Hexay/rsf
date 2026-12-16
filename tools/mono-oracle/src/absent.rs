//! Objects a recorded path goes through that the graph has to create first: without them vanilla runs on a null
//! the recorded game didn't have, and the vector it makes is wrong.

use serde_json::Value;

use crate::graph::{Cur, Graph, Member};
use crate::mono::{Class, P};
use crate::reflect::Kind;

/// ECMA TypeAttributes.
pub const INTERFACE: u32 = 0x20;
const ABSTRACT: u32 = 0x80;

/// The classes behind an interface-typed field; the first with the path's next member is taken.
const IMPLEMENTORS: &[(&str, &[&str])] = &[("IFuelSystem", &["EntityFuelSystem", "HumanFuelSystem"])];

impl Graph<'_> {
    /// A new object for an empty `k` slot whose path goes on with `next`, server-side where it has an `isServer`.
    /// Gotcha: Mono creates an instance of an interface without complaint, and the first call on it segfaults.
    pub(crate) fn absent(&mut self, k: Class, next: &str) -> Result<P, String> {
        let m = self.m;
        let k = if m.class_flags(k) & (INTERFACE | ABSTRACT) == 0 { k } else { self.implementor(k, next)? };
        let o = m.instance(k, true).or_else(|_| m.instance(k, false))?;
        // gotcha: a UnityEngine.Object without a native pointer is `== null` to managed code (IOEntity.sourceItem)
        crate::engine::adopt(m, o);
        if let Some(Member::Field(at)) = self.member(Cur::Obj(o), "isServer") {
            self.write(at, &Value::Bool(true))?;
        }
        Ok(o)
    }

    fn implementor(&self, k: Class, next: &str) -> Result<Class, String> {
        let m = self.m;
        let name = m.class_name(k);
        let of = IMPLEMENTORS.iter().find(|(i, _)| *i == name).map_or(&[][..], |(_, c)| c);
        of.iter()
            .filter_map(|c| m.find_class(c))
            .find(|&c| m.field(c, next).is_some() || m.accessor(c, next, false).is_some())
            .ok_or_else(|| format!("{name}: abstract, no class known with {next}"))
    }

    /// The object behind the null property `seg` (`inventory => _inventory`), created in its backing field.
    pub(crate) fn fill_backing(&mut self, owner: Cur, seg: &str, next: &str) -> Result<P, String> {
        let m = self.m;
        let empty = [format!("_{seg}"), format!("<{seg}>k__BackingField")].iter().find_map(|f| match self.member(owner, f)? {
            Member::Field(at) => match m.kind(at.ty) {
                Kind::Ref(k) if at.read_ptr().is_null() => Some((at, k)),
                _ => None,
            },
            Member::Prop(..) => None,
        });
        let (at, k) = empty.ok_or_else(|| format!("{seg}: a struct or null property on the path"))?;
        let o = self.absent(k, next)?;
        m.store_ref(at.owner, at.addr, o);
        Ok(o)
    }
}
