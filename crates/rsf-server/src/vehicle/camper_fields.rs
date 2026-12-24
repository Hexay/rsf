//! `VehicleModuleCamper`'s container refs under vanilla's names, on its saved `camperModule`: a vector's pre state sets
//! them, its post reads them.

use bevy_ecs::prelude::{Entity, World};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::CamperModule;
use serde_json::Value;

use crate::entity::saved::Restored;
use crate::probe::{V, inventory};
use crate::watch::Field;

fn read(w: &World, e: Entity, id: fn(&CamperModule) -> NetworkableId) -> Option<V> {
    w.get::<Restored>(e)?.0.camper_module.as_deref().map(|c| V::Id(id(c).0))
}

fn set(w: &mut World, e: Entity, v: &Value, slot: fn(&mut CamperModule) -> &mut NetworkableId) -> Result<(), String> {
    let id = v.as_u64().ok_or_else(|| format!("not a net id: {v}"))?;
    let mut r = w.get_mut::<Restored>(e).ok_or("no saved state")?;
    let c = r.0.camper_module.as_deref_mut().ok_or("no camperModule")?;
    *slot(c) = NetworkableId(id);
    Ok(())
}

inventory::submit! {
    Field {
        path: "activeLocker",
        read: |w, e| read(w, e, |c| c.locker_id),
        set: Some(|w, e, v| set(w, e, v, |c| &mut c.locker_id)),
    }
}

inventory::submit! {
    Field {
        path: "activeBbq",
        read: |w, e| read(w, e, |c| c.bbq_id),
        set: Some(|w, e, v| set(w, e, v, |c| &mut c.bbq_id)),
    }
}

inventory::submit! {
    Field {
        path: "activeStorage",
        read: |w, e| read(w, e, |c| c.storage_id),
        set: Some(|w, e, v| set(w, e, v, |c| &mut c.storage_id)),
    }
}
