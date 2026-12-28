//! Held weapons' non-saved fields by vanilla name (`watch::Field`, crate::vector).

use crate::deployable::ctx;
use crate::entity::held::Held;
use crate::entity::holster::Vis;
use crate::probe::V;

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "hasThrown",
        read: |w, e| ctx::is(w, e, "Boomerang").then(|| V::Bool(super::boomerang::has_thrown(w, e))),
        set: Some(|w, e, v| {
            let thrown = v.as_bool().ok_or("not a bool")?;
            super::boomerang::mark_thrown(w, e, thrown);
            Ok(())
        }),
    }
}

// `heldEntityVisState`: `UNSET` 0 and `GenericVis` 4 are not modelled (`holster::Vis`)
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "currentVisState",
        read: |w, e| {
            w.get::<Held>(e).map(|h| {
                V::Int(match h.vis {
                    Vis::Invis => 1,
                    Vis::Hand => 2,
                    Vis::Holster => 3,
                })
            })
        },
        set: Some(|w, e, v| {
            let vis = match v.as_u64() {
                Some(1) => Vis::Invis,
                Some(2) => Vis::Hand,
                Some(3) => Vis::Holster,
                _ => return Err(crate::vector::fields::UNMODELLED.into()),
            };
            w.get_mut::<Held>(e).ok_or("no Held")?.vis = vis;
            Ok(())
        }),
    }
}
